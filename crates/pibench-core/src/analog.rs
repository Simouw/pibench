//! Hybrid analog co-simulation.
//!
//! The digital engine remains authoritative for GPIO modes, pulls, interrupts,
//! component state and time.  When a circuit contains an analog device
//! (capacitor, diode, transistor, potentiometer, signal source) the electrical
//! network is handed to ngspice through the isolated `pibench-analog` worker.
//!
//! The netlist is built from the same netlist/terminal graph as the digital
//! solver, so wires and breadboard buses are identical in both modes.  Dynamic
//! values (GPIO levels, battery voltage, driver outputs, switch/pot states,
//! signal waveform, capacitor initial conditions) are applied with `alter`
//! before each transient segment; the topology is reloaded only when it
//! actually changes.
//!
//! Segments are 1-20 ms.  Capacitor voltages and inductor currents are carried
//! into the next segment via `alter @device[ic]`, which makes the segmented
//! simulation continuous for the supported devices.  This is a documented
//! co-simulation strategy, not a continuous transient solver.

use crate::circuit::{Circuit, DriverOutputs, LiveState, PinState};
use rustc_hash::FxHashMap;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc;

/* ------------------------------------------------------------------ */
/* netlist building                                                    */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone)]
pub struct AnalogBuild {
    pub text: String,
    pub outputs: Vec<String>,
    pub alters: Vec<(String, f64)>,
    /// every non-ground net included in the netlist
    pub nets: Vec<(u32, String)>,
    /// component id -> (net a, net b) of each capacitor
    pub caps: Vec<(String, u32, u32)>,
    /// component id -> current expression for each LED / diode
    pub leds: Vec<(String, String)>,
    pub diodes: Vec<(String, String)>,
    /// component id -> (net a, net b) of each inductor
    pub inds: Vec<(String, u32, u32)>,
    /// component id -> current expression for each inductor
    pub inductor_currents: Vec<(String, String)>,
    /// nets worth showing on the scope
    pub interesting: Vec<u32>,
}

fn node(net: u32, ground: u32) -> String {
    if net == ground {
        "0".to_string()
    } else {
        format!("n{net}")
    }
}

fn signal_value(w: &str, amp: f64, freq: f64, offset: f64, duty: f64, t: f64) -> f64 {
    let phase = (t * freq).rem_euclid(1.0);
    match w {
        "sine" => offset + amp * (std::f64::consts::TAU * phase).sin(),
        "square" => offset + if phase < duty { amp } else { -amp },
        "pulse" => offset + if phase < duty { amp } else { 0.0 },
        "triangle" => offset + amp * (4.0 * (phase - 0.5).abs() - 1.0),
        "sawtooth" => offset + amp * (2.0 * phase - 1.0),
        _ => offset,
    }
}

pub fn build(
    c: &Circuit,
    pins: &FxHashMap<i32, PinState>,
    live: &LiveState,
    drivers: &FxHashMap<String, DriverOutputs>,
    cap_v: &FxHashMap<String, f64>,
    ind_i: &FxHashMap<String, f64>,
    time_s: f64,
    dig: &crate::digital::DigitalState,
    prot: &crate::protocol::ProtocolState,
) -> Result<AnalogBuild, String> {
    let ground = c.netlist.ground_net.ok_or_else(|| {
        "analog simulation needs a ground reference (a Raspberry Pi GND or a ground symbol)"
            .to_string()
    })?;
    let mut lines: Vec<String> = vec!["* PiBench hybrid analog circuit".to_string()];
    let mut used: BTreeSet<u32> = BTreeSet::new();
    let mut alters: Vec<(String, f64)> = Vec::new();
    let mut outputs: BTreeSet<String> = BTreeSet::new();
    let mut caps = Vec::new();
    let mut leds = Vec::new();
    let mut diodes = Vec::new();
    let mut inds = Vec::new();
    let mut inductor_currents = Vec::new();
    let mut interesting: BTreeSet<u32> = BTreeSet::new();
    let mut defined_models: BTreeSet<String> = BTreeSet::new();

    // GPIO drivers and pulls
    for (bcm, net) in &c.netlist.pin_net {
        let Some(ps) = pins.get(bcm) else { continue };
        let nd = node(*net, ground);
        used.insert(*net);
        if ps.connected || ps.mode != 0 || ps.pull != 0 {
            interesting.insert(*net);
        }
        match ps.mode {
            1 => {
                lines.push(format!("Vg{bcm} nsg{bcm} 0 0"));
                lines.push(format!("Rg{bcm} nsg{bcm} {nd} 25"));
                alters.push((format!("Vg{bcm}"), if ps.value { 3.3 } else { 0.0 }));
            }
            2 | 4 => {
                lines.push(format!("Vg{bcm} nsg{bcm} 0 0"));
                lines.push(format!("Rg{bcm} nsg{bcm} {nd} 25"));
                alters.push((format!("Vg{bcm}"), 3.3 * ps.duty.clamp(0.0, 1.0)));
            }
            0 => {
                if ps.pull == 2 || ps.pull == 1 {
                    lines.push(format!("Vp{bcm} nsp{bcm} 0 0"));
                    lines.push(format!("Rp{bcm} nsp{bcm} {nd} 50000"));
                    alters.push((format!("Vp{bcm}"), if ps.pull == 2 { 3.3 } else { 0.0 }));
                }
            }
            _ => {}
        }
    }

    // explicit rails (board 3V3/5V and standalone supplies)
    for (i, (net, volts)) in c.netlist.rails.iter().enumerate() {
        let nd = node(*net, ground);
        lines.push(format!("Vrail{i} nsr{i} 0 0"));
        lines.push(format!("Rrail{i} nsr{i} {nd} 0.05"));
        alters.push((format!("Vrail{i}"), *volts));
        used.insert(*net);
    }

    // Sensor-model and bit-banged protocol drives (ultrasonic echo, ADC0832
    // data output, ...) must also exist in the ngspice netlist; otherwise a
    // program reading them in an analog circuit would always see 0 V.
    for (i, (net, level)) in live.sensor_nets.iter().enumerate() {
        let nd = node(*net, ground);
        lines.push(format!("Vsn{i} nssn{i} 0 0"));
        lines.push(format!("Rsn{i} nssn{i} {nd} 25"));
        alters.push((format!("Vsn{i}"), if *level { 3.3 } else { 0.0 }));
        used.insert(*net);
        interesting.insert(*net);
    }

    for (i, r) in c.resistors.iter().enumerate() {
        let a = node(r.a, ground);
        let b = node(r.b, ground);
        lines.push(format!("Rr{i} {a} {b} {:.6}", r.ohms.max(0.01)));
        used.insert(r.a);
        used.insert(r.b);
    }

    for (i, cap) in c.capacitors.iter().enumerate() {
        let a = node(cap.a, ground);
        let b = node(cap.b, ground);
        lines.push(format!("Cc{i} {a} {b} {:.12} ic=0", cap.farads.max(1e-12)));
        let ic = cap_v.get(&cap.component).copied().unwrap_or(0.0);
        alters.push((format!("@cc{i}[ic]"), ic));
        caps.push((cap.component.clone(), cap.a, cap.b));
        used.insert(cap.a);
        used.insert(cap.b);
        interesting.insert(cap.a);
        interesting.insert(cap.b);
    }

    for (i, d) in c.diodes.iter().enumerate() {
        let a = node(d.anode, ground);
        let k = node(d.cathode, ground);
        let mid = format!("nd{i}");
        lines.push(format!("VsenD{i} {a} {mid} 0"));
        lines.push(format!("Dd{i} {mid} {k} {}", d.model_name));
        if !d.spice_model.trim().is_empty() {
            if defined_models.insert(d.model_name.clone()) {
                lines.push(d.spice_model.trim().to_string());
            }
        } else {
            lines.push(format!(
                ".model {} D ( IS=1e-14 N=1.8 RS={:.3} )",
                d.model_name,
                d.ron.max(0.001)
            ));
        }
        outputs.insert(format!("i(vsenD{i})"));
        diodes.push((d.component.clone(), format!("i(vsenD{i})")));
        used.insert(d.anode);
        used.insert(d.cathode);
        interesting.insert(d.anode);
        interesting.insert(d.cathode);
    }

    for (i, l) in c.inductors.iter().enumerate() {
        let a = node(l.a, ground);
        let b = node(l.b, ground);
        let mid = format!("nli{i}");
        lines.push(format!("VsenI{i} {a} {mid} 0"));
        lines.push(format!("L{i} {mid} {b} {:.9} ic=0", l.henries.max(1e-12)));
        let ic = ind_i.get(&l.component).copied().unwrap_or(0.0);
        alters.push((format!("@l{i}[ic]"), ic));
        outputs.insert(format!("i(vsenI{i})"));
        inductor_currents.push((l.component.clone(), format!("i(vsenI{i})")));
        inds.push((l.component.clone(), l.a, l.b));
        used.insert(l.a);
        used.insert(l.b);
        interesting.insert(l.a);
    }

    for (i, q) in c.pnps.iter().enumerate() {
        lines.push(format!(
            "Qp{i} {} {} {} {}",
            node(q.collector, ground),
            node(q.base, ground),
            node(q.emitter, ground),
            q.model_name
        ));
        if !q.spice_model.trim().is_empty() {
            if defined_models.insert(q.model_name.clone()) {
                lines.push(q.spice_model.trim().to_string());
            }
        } else {
            lines.push(format!(
                ".model {} PNP ( IS=1e-14 BF=180 VAF=60 IKF=0.1 RB=10 RC=1 )",
                q.model_name
            ));
        }
        for n in [q.collector, q.base, q.emitter] {
            used.insert(n);
            interesting.insert(n);
        }
    }

    for (i, m) in c.moses.iter().enumerate() {
        // body tied to source keeps the model 3-terminal and avoids an
        // unconnected substrate node
        lines.push(format!(
            "M{i} {} {} {} {} {}",
            node(m.drain, ground),
            node(m.gate, ground),
            node(m.source, ground),
            node(m.source, ground),
            m.model_name
        ));
        if !m.spice_model.trim().is_empty() {
            if defined_models.insert(m.model_name.clone()) {
                lines.push(m.spice_model.trim().to_string());
            }
        } else if m.p_channel {
            lines.push(format!(
                ".model {} PMOS ( LEVEL=1 VTO=-2.0 KP=0.5m LAMBDA=0.02 )",
                m.model_name
            ));
        } else {
            lines.push(format!(
                ".model {} NMOS ( LEVEL=1 VTO=2.0 KP=0.6m LAMBDA=0.02 )",
                m.model_name
            ));
        }
        for n in [m.drain, m.gate, m.source] {
            used.insert(n);
            interesting.insert(n);
        }
    }

    for (i, op) in c.opamps.iter().enumerate() {
        let inp = node(op.inp, ground);
        let inn = node(op.inn, ground);
        let out = node(op.out, ground);
        let vcc = if op.vcc == u32::MAX {
            None
        } else {
            Some(node(op.vcc, ground))
        };
        let vee = if op.vee == u32::MAX {
            None
        } else {
            Some(node(op.vee, ground))
        };
        let sub = &op.model_name;
        lines.push(format!(
            "Xop{i} {inp} {inn} {out} {} {} {sub}",
            vcc.clone().unwrap_or_else(|| "0".into()),
            vee.clone().unwrap_or_else(|| "0".into())
        ));
        lines.push(format!(".subckt {sub} inp inn out vcc vee"));
        lines.push("Rin inp inn 2Meg".to_string());
        lines.push(format!("Ea n1 0 inp inn {:.1}", op.gain.max(1.0)));
        lines.push("Ro n1 out 75".to_string());
        let clamp = format!("DCLAMP{i}");
        lines.push(format!("Dcl1 out vcc {clamp}"));
        lines.push(format!("Dcl2 vee out {clamp}"));
        lines.push("Rleako out 0 1G".to_string());
        lines.push(format!(".model {clamp} D ( IS=1e-12 N=1 RS=8 )"));
        lines.push(".ends".to_string());
        used.insert(op.inp);
        used.insert(op.inn);
        used.insert(op.out);
        interesting.insert(op.out);
    }

    for (i, r) in c.regulators.iter().enumerate() {
        let vin = node(r.vin, ground);
        let vout = node(r.vout, ground);
        let g = node(r.gnd, ground);
        lines.push(format!(
            "Breg{i} nreg{i} {g} V = min(max(v({vin})-{:.3},{g}), {:.3})",
            r.dropout.max(0.0),
            r.volts.max(0.0)
        ));
        lines.push(format!("Rreg{i} nreg{i} {vout} {:.3}", r.ron.max(0.01)));
        used.insert(r.vin);
        used.insert(r.vout);
        interesting.insert(r.vout);
    }

    for (i, r) in c.relays.iter().enumerate() {
        let ca = node(r.coil_a, ground);
        let cb = node(r.coil_b, ground);
        let com = node(r.com, ground);
        let no = node(r.no, ground);
        let nc = node(r.nc, ground);
        lines.push(format!("Rcoil{i} {ca} {cb} {:.3}", r.coil_r.max(1.0)));
        lines.push(format!("Sno{i} {com} {no} {ca} {cb} SW{i}"));
        lines.push(format!("Snc{i} {com} {nc} {cb} {ca} SW{i}"));
        lines.push(format!(
            ".model SW{i} SW ( ROFF=1e9 RON=0.08 VT={:.3} VH={:.3} )",
            r.pickup.max(0.1),
            r.hysteresis.max(0.01)
        ));
        for n in [r.coil_a, r.coil_b, r.com, r.no, r.nc] {
            used.insert(n);
            interesting.insert(n);
        }
    }

    for (i, v) in c.varres.iter().enumerate() {
        let r_ohm = crate::circuit::sensor_resistance(v, live);
        lines.push(format!(
            "Rvar{i} {} {} {:.3}",
            node(v.a, ground),
            node(v.b, ground),
            r_ohm.max(0.01)
        ));
        used.insert(v.a);
        used.insert(v.b);
        interesting.insert(v.a);
    }

    for (i, cs) in c.current_sources.iter().enumerate() {
        lines.push(format!(
            "Ics{i} {} {} {:.6}",
            node(cs.pos, ground),
            node(cs.neg, ground),
            cs.amps
        ));
        used.insert(cs.pos);
        used.insert(cs.neg);
    }

    for (i, q) in c.npns.iter().enumerate() {
        lines.push(format!(
            "Qn{i} {} {} {} {}",
            node(q.collector, ground),
            node(q.base, ground),
            node(q.emitter, ground),
            q.model_name
        ));
        if !q.spice_model.trim().is_empty() {
            if defined_models.insert(q.model_name.clone()) {
                lines.push(q.spice_model.trim().to_string());
            }
        }
        for n in [q.collector, q.base, q.emitter] {
            used.insert(n);
            interesting.insert(n);
        }
    }

    for (i, p) in c.pots.iter().enumerate() {
        lines.push(format!(
            "Rpa{i} {} {} 10000",
            node(p.a, ground),
            node(p.w, ground)
        ));
        lines.push(format!(
            "Rpb{i} {} {} 10000",
            node(p.w, ground),
            node(p.b, ground)
        ));
        let pos = live
            .pots
            .get(&p.component)
            .copied()
            .unwrap_or(p.position)
            .clamp(0.0, 1.0);
        let ra = (p.ohms * pos).max(0.1);
        let rb = (p.ohms * (1.0 - pos)).max(0.1);
        alters.push((format!("Rpa{i}"), ra));
        alters.push((format!("Rpb{i}"), rb));
        for n in [p.a, p.w, p.b] {
            used.insert(n);
            interesting.insert(n);
        }
    }

    for (i, s) in c.signals.iter().enumerate() {
        lines.push(format!(
            "Vgen{i} {} {} 0",
            node(s.pos, ground),
            node(s.neg, ground)
        ));
        alters.push((
            format!("Vgen{i}"),
            signal_value(
                &s.waveform,
                s.amplitude,
                s.frequency,
                s.offset,
                s.duty,
                time_s,
            ),
        ));
        used.insert(s.pos);
        used.insert(s.neg);
        interesting.insert(s.pos);
        interesting.insert(s.neg);
    }

    for (i, m) in c.motors.iter().enumerate() {
        lines.push(format!(
            "Rm{i} {} {} {:.4}",
            node(m.pos, ground),
            node(m.neg, ground),
            m.rm.max(0.1)
        ));
        used.insert(m.pos);
        used.insert(m.neg);
        interesting.insert(m.pos);
        interesting.insert(m.neg);
    }

    for (i, b) in c.batteries.iter().enumerate() {
        lines.push(format!("Vb{i} nbp{i} nbn{i} 0"));
        lines.push(format!("Rbp{i} nbp{i} {} 0.15", node(b.pos, ground)));
        lines.push(format!("Rbn{i} {} nbn{i} 0.15", node(b.neg, ground)));
        alters.push((format!("Vb{i}"), b.volts));
        used.insert(b.pos);
        used.insert(b.neg);
    }

    for (i, s) in c.switches.iter().enumerate() {
        match s.kind {
            crate::circuit::SwitchKind::Button => {
                let closed = *live.buttons.get(&s.component).unwrap_or(&false);
                let throw = s.throws[0];
                lines.push(format!(
                    "Rsw{i} {} {} 1000000000000",
                    node(s.common, ground),
                    node(throw, ground)
                ));
                alters.push((format!("Rsw{i}"), if closed { 0.05 } else { 1e12 }));
                used.insert(s.common);
                used.insert(throw);
            }
            crate::circuit::SwitchKind::Toggle => {
                let pos = (*live.switches.get(&s.component).unwrap_or(&0)).min(1) as usize;
                if let Some(l1) = s.throws.first() {
                    lines.push(format!(
                        "RswA{i} {} {} 1000000000000",
                        node(s.common, ground),
                        node(*l1, ground)
                    ));
                    alters.push((format!("RswA{i}"), if pos == 0 { 0.05 } else { 1e12 }));
                    used.insert(*l1);
                }
                if let Some(l2) = s.throws.get(1) {
                    lines.push(format!(
                        "RswB{i} {} {} 1000000000000",
                        node(s.common, ground),
                        node(*l2, ground)
                    ));
                    alters.push((format!("RswB{i}"), if pos == 1 { 0.05 } else { 1e12 }));
                    used.insert(*l2);
                }
                used.insert(s.common);
            }
        }
    }

    // L293D behavioural outputs (computed by the engine, injected as sources)
    for (i, d) in c.drivers.iter().enumerate() {
        let ds = drivers.get(&d.component).cloned().unwrap_or_default();
        let gnd = node(d.gnd, ground);
        for k in 0..4 {
            let out = [d.out1, d.out2, d.out3, d.out4][k];
            let (v, on) = match k {
                0 => (ds.out1, ds.driving[0]),
                1 => (ds.out2, ds.driving[1]),
                2 => (ds.out3, ds.driving[2]),
                _ => (ds.out4, ds.driving[3]),
            };
            lines.push(format!("Vd{i}_{k} nsd{i}_{k} {gnd} 0"));
            lines.push(format!(
                "Rd{i}_{k} nsd{i}_{k} {} 1000000000000",
                node(out, ground)
            ));
            alters.push((format!("Vd{i}_{k}"), v));
            alters.push((format!("Rd{i}_{k}"), if on { 0.5 } else { 1e12 }));
            used.insert(out);
            interesting.insert(out);
        }
    }

    // Digital kernel outputs are real drivers in the analog netlist too.
    for (i, cfg) in c.digital.iter().enumerate() {
        for (k, net) in cfg.outputs.iter().enumerate() {
            let Some(level) = dig.output_level(&cfg.component, k) else {
                continue;
            };
            let nd = node(*net, ground);
            lines.push(format!("Vdig{i}_{k} nsdig{i}_{k} 0 0"));
            lines.push(format!("Rdig{i}_{k} nsdig{i}_{k} {nd} 25"));
            alters.push((format!("Vdig{i}_{k}"), if level { 3.3 } else { 0.0 }));
            used.insert(*net);
            interesting.insert(*net);
        }
    }

    // Protocol device pins are real drivers in the analog netlist too.
    for (i, cfg) in c.protocols.iter().enumerate() {
        for (k, net) in cfg.outputs.iter().enumerate() {
            let Some(level) = prot.output_level(&cfg.component, k) else {
                continue;
            };
            let nd = node(*net, ground);
            lines.push(format!("Vpr{i}_{k} nspr{i}_{k} 0 0"));
            lines.push(format!("Rpr{i}_{k} nspr{i}_{k} {nd} 25"));
            alters.push((format!("Vpr{i}_{k}"), if level { 3.3 } else { 0.0 }));
            used.insert(*net);
            interesting.insert(*net);
        }
        for (k, net) in cfg.analog_outputs.iter().enumerate() {
            let v = prot.analog_value(&cfg.component, k);
            let nd = node(*net, ground);
            lines.push(format!("Vpa{i}_{k} nspa{i}_{k} 0 0"));
            lines.push(format!("Rpa{i}_{k} nspa{i}_{k} {nd} 25"));
            alters.push((format!("Vpa{i}_{k}"), v));
            used.insert(*net);
            interesting.insert(*net);
        }
        for (k, net) in cfg.pwm_outputs.iter().enumerate() {
            if let Some(duty) = prot.pwm_duty(&cfg.component, k) {
                let nd = node(*net, ground);
                lines.push(format!("Vpp{i}_{k} nspp{i}_{k} 0 0"));
                lines.push(format!("Rpp{i}_{k} nspp{i}_{k} {nd} 25"));
                // average of the PWM waveform, as a slow load sees it
                alters.push((format!("Vpp{i}_{k}"), 3.3 * duty));
                used.insert(*net);
                interesting.insert(*net);
            }
        }
    }

    // LEDs with a current sense source
    for (i, led) in c.leds.iter().enumerate() {
        let a = node(led.anode, ground);
        let k = node(led.cathode, ground);
        let mid = format!("nl{i}");
        lines.push(format!("VsenL{i} {a} {mid} 0"));
        lines.push(format!("Dl{i} {mid} {k} LED{i}"));
        lines.push(format!(
            ".model LED{i} D ( IS=1e-20 N=1.9 RS={:.3} )",
            led.ron.max(0.1)
        ));
        outputs.insert(format!("i(vsenL{i})"));
        leds.push((led.component.clone(), format!("i(vsenL{i})")));
        used.insert(led.anode);
        used.insert(led.cathode);
        interesting.insert(led.anode);
        interesting.insert(led.cathode);
    }

    // leaks keep floating sections solvable
    for n in &used {
        if *n != ground {
            lines.push(format!("Rleak{n} n{n} 0 1000000000"));
        }
    }
    let mut nets = Vec::new();
    for n in &used {
        if *n == ground {
            continue;
        }
        let name = format!("n{n}");
        outputs.insert(format!("v({name})"));
        nets.push((*n, name));
    }

    Ok(AnalogBuild {
        text: lines.join("\n") + "\n",
        outputs: outputs.into_iter().collect(),
        alters,
        nets,
        caps,
        leds,
        diodes,
        inds,
        inductor_currents,
        interesting: interesting.into_iter().collect(),
    })
}

/* ------------------------------------------------------------------ */
/* worker process                                                      */
/* ------------------------------------------------------------------ */

fn worker_path() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("PIBENCH_ANALOG_WORKER") {
        let p = PathBuf::from(p);
        if p.exists() {
            return Some(p);
        }
    }
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    for rel in [
        "pibench-analog",
        "pibench-analog.exe",
        "../pibench-analog",
        "../pibench-analog.exe",
        "../../target/debug/pibench-analog",
        "../../target/release/pibench-analog",
        "../lib/pibench/pibench-analog",
    ] {
        let p = dir.join(rel);
        if p.exists() {
            return Some(p);
        }
    }
    None
}

pub struct AnalogRunner {
    child: Child,
    stdin: BufWriter<ChildStdin>,
    stdout: BufReader<ChildStdout>,
    _log_thread: Option<std::thread::JoinHandle<()>>,
    log_rx: Option<mpsc::Receiver<String>>,
}

impl AnalogRunner {
    pub fn spawn() -> Result<Self, String> {
        let path = worker_path().ok_or_else(|| {
            "analog worker 'pibench-analog' not found; build it with cargo build -p pibench-analog".to_string()
        })?;
        let mut child = Command::new(&path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("cannot start {}: {e}", path.display()))?;
        let stdin = BufWriter::new(child.stdin.take().ok_or("no stdin")?);
        let stdout = BufReader::new(child.stdout.take().ok_or("no stdout")?);
        let stderr = BufReader::new(child.stderr.take().ok_or("no stderr")?);
        let (tx, rx) = mpsc::channel();
        let t = std::thread::Builder::new()
            .name("pibench-analog-log".into())
            .spawn(move || {
                for line in stderr.lines().map_while(Result::ok) {
                    let _ = tx.send(line);
                }
            })
            .map_err(|e| format!("analog log thread: {e}"))?;
        Ok(Self {
            child,
            stdin,
            stdout,
            _log_thread: Some(t),
            log_rx: Some(rx),
        })
    }

    pub fn drain_logs(&mut self, mut f: impl FnMut(&str)) {
        if let Some(rx) = &self.log_rx {
            while let Ok(line) = rx.try_recv() {
                if !line.trim().is_empty() {
                    f(&line);
                }
            }
        }
    }

    fn request(&mut self, v: Value) -> Result<Value, String> {
        let line = serde_json::to_string(&v).map_err(|e| format!("json: {e}"))?;
        writeln!(self.stdin, "{line}").map_err(|e| format!("worker write: {e}"))?;
        self.stdin
            .flush()
            .map_err(|e| format!("worker flush: {e}"))?;
        let mut line = String::new();
        let n = self
            .stdout
            .read_line(&mut line)
            .map_err(|e| format!("worker read: {e}"))?;
        if n == 0 {
            let _ = self.child.try_wait();
            return Err("analog worker exited".to_string());
        }
        let v: Value = serde_json::from_str(&line).map_err(|e| format!("worker reply: {e}"))?;
        if v.get("ok").and_then(|b| b.as_bool()) == Some(true) {
            Ok(v)
        } else {
            Err(v
                .get("error")
                .and_then(|e| e.as_str())
                .unwrap_or("analog worker error")
                .to_string())
        }
    }

    pub fn load(&mut self, netlist: &str, outputs: &[String]) -> Result<(), String> {
        self.request(json!({
            "cmd": "load",
            "netlist": netlist,
            "outputs": outputs,
        }))
        .map(|_| ())
    }

    pub fn step(
        &mut self,
        duration_us: f64,
        step_us: f64,
        alters: &[(String, f64)],
    ) -> Result<FxHashMap<String, f64>, String> {
        let alters: Vec<Value> = alters
            .iter()
            .map(|(name, value)| json!({"name": name, "value": value}))
            .collect();
        let reply = self.request(json!({
            "cmd": "step",
            "duration_us": duration_us,
            "step_us": step_us,
            "alters": alters,
        }))?;
        let values = reply
            .get("values")
            .and_then(|v| v.as_object())
            .ok_or("worker returned no values")?;
        let mut out = FxHashMap::default();
        for (k, v) in values {
            if let Some(n) = v.as_f64() {
                out.insert(k.clone(), n);
            }
        }
        Ok(out)
    }
}

impl Drop for AnalogRunner {
    fn drop(&mut self) {
        let _ = writeln!(self.stdin, "{{\"cmd\":\"quit\"}}");
        let _ = self.stdin.flush();
        std::thread::sleep(std::time::Duration::from_millis(10));
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
