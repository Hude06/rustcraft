#![forbid(unsafe_code)]

//! rustcraft-headless: the port-side test runner.
//! Reads case files from $SWARM_CASES, runs the Emberfall engine with a fixed
//! tick clock, and writes traces per ref/HARNESS.md §4 to $SWARM_OUT.

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use rustcraft::sim::{Engine, Input};

struct Case {
    seed: u64,
    ticks: u64,
    inputs: Vec<Input>,
}

fn parse_args() -> Result<(String, PathBuf, PathBuf, bool), String> {
    let mut category = None;
    let mut cases = PathBuf::from(env::var("SWARM_CASES").unwrap_or_else(|_| "cases".into()));
    let mut out = PathBuf::from(env::var("SWARM_OUT").unwrap_or_else(|_| "out".into()));
    let mut smoke = false;
    let mut args = env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--category" => category = args.next(),
            "--cases" => cases = PathBuf::from(args.next().ok_or("--cases needs a value")?),
            "--out" => out = PathBuf::from(args.next().ok_or("--out needs a value")?),
            "--smoke" => smoke = true,
            other => return Err(format!("unknown arg {other}")),
        }
    }
    let category = category.ok_or("missing --category")?;
    Ok((category, cases, out, smoke))
}

fn load_cases(dir: &PathBuf) -> Result<Vec<Case>, String> {
    let mut paths: Vec<_> = fs::read_dir(dir)
        .map_err(|e| format!("cannot read {}: {e}", dir.display()))?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("json"))
        .collect();
    paths.sort();
    let mut cases = Vec::new();
    for p in paths {
        let text = fs::read_to_string(&p).map_err(|e| format!("{e}"))?;
        for line in text.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let v: serde_json::Value =
                serde_json::from_str(line).map_err(|e| format!("{}: {e}", p.display()))?;
            let inputs = v["inputs"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|i| {
                            Some(Input {
                                tick: i["tick"].as_u64()?,
                                op: i["op"].as_str()?.to_string(),
                                dx: i["dx"].as_f64().unwrap_or(0.0),
                                dz: i["dz"].as_f64().unwrap_or(0.0),
                                target: i["target"].as_object().map(|t| {
                                    (
                                        t["x"].as_i64().unwrap_or(0),
                                        t["y"].as_i64().unwrap_or(0),
                                        t["z"].as_i64().unwrap_or(0),
                                    )
                                }),
                                recipe: i["recipe"].as_u64(),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            cases.push(Case {
                seed: v["seed"].as_i64().ok_or("case missing seed")? as u64,
                ticks: v["ticks"].as_u64().ok_or("case missing ticks")?,
                inputs,
            });
        }
    }
    Ok(cases)
}

fn main() -> ExitCode {
    let (category, cases_dir, out, smoke) = match parse_args() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("rustcraft-headless: {e}");
            return ExitCode::from(2);
        }
    };
    let cases = match load_cases(&cases_dir) {
        Ok(c) if !c.is_empty() => c,
        Ok(_) => {
            eprintln!("no case files in {}", cases_dir.display());
            return ExitCode::FAILURE;
        }
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    fs::create_dir_all(&out).ok();
    for (i, case) in cases.iter().enumerate() {
        let mut eng = Engine::new(case.seed);
        let n = if smoke {
            100
        } else {
            match category.as_str() {
                "worldgen" => 200,
                "mobs" => 300,
                "fluids" => 200,
                "redstone" => 150,
                "craft" => 300,
                _ => case.ticks,
            }
        };
        let mut trace = String::new();
        for t in 0..n {
            let tick_inputs: Vec<Input> =
                case.inputs.iter().filter(|inp| inp.tick == t).cloned().collect();
            eng.step(&tick_inputs);
            trace.push_str(&format!(
                "T{} {} {} {} {:.4},{:.4},{:.4},{:.2},{:.2},{:.1},{}\n",
                t,
                eng.state_hash(),
                eng.tick_changes(),
                eng.entity_hash(),
                eng.x(),
                eng.y(),
                eng.z(),
                eng.yaw(),
                eng.pitch(),
                eng.health(),
                eng.inv_str()
            ));
        }
        if fs::write(out.join(format!("case{i}.trace")), trace).is_err() {
            eprintln!("cannot write trace");
            return ExitCode::FAILURE;
        }
        if category == "save" {
            fs::write(out.join(format!("case{i}.save")), eng.save()).ok();
        }
        if category == "worldgen" {
            fs::write(out.join("worldgen.txt"), eng.worldgen_dump()).ok();
        }
    }
    eprintln!(
        "rustcraft-headless: ran {} case(s), category {category}, wrote traces to {}",
        cases.len(),
        out.display()
    );
    ExitCode::SUCCESS
}