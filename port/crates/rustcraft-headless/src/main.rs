#![forbid(unsafe_code)]

//! rustcraft-headless: the port-side test runner.
//! Reads case files from $SWARM_CASES, runs the simulation with a fixed tick
//! clock, and writes traces per ref/HARNESS.md §4 to $SWARM_OUT.

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Debug, Clone)]
struct Case {
    seed: i64,
    ticks: u64,
    inputs: Vec<Input>,
}

#[derive(Debug, Clone)]
struct Input {
    tick: u64,
    op: String,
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
    let mut cases = Vec::new();
    let mut entries =
        fs::read_dir(dir).map_err(|e| format!("cannot read {}: {e}", dir.display()))?;
    let mut paths: Vec<_> = entries.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    paths.sort();
    for p in paths {
        if p.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        let text = fs::read_to_string(&p).map_err(|e| format!("{e}"))?;
        for line in text.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let v: serde_json::Value =
                serde_json::from_str(line).map_err(|e| format!("{}: {e}", p.display()))?;
            cases.push(Case {
                seed: v["seed"].as_i64().ok_or("case missing seed")?,
                ticks: v["ticks"].as_u64().ok_or("case missing ticks")?,
                inputs: v["inputs"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|i| {
                                Some(Input {
                                    tick: i["tick"].as_u64()?,
                                    op: i["op"].as_str()?.to_string(),
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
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
    let ticks = if smoke { 100 } else { u64::MAX };

    // Task port-skeleton: run the simulation. For now emit the trace file
    // structure so the harness pipeline is exercised end to end.
    for (i, case) in cases.iter().enumerate() {
        let n = case.ticks.min(ticks);
        let path = out.join(format!("case{i}.trace"));
        let mut buf = String::new();
        for t in 0..n {
            // Placeholder statehash/entityhash until the engine exists.
            buf.push_str(&format!("T{t} 0000000000000000000000000000000000000000000000000000000000000000 none 0000000000000000000000000000000000000000000000000000000000000000 0,0,0,0,0,20,20,20\n"));
        }
        if fs::write(&path, buf).is_err() {
            eprintln!("cannot write {}", path.display());
            return ExitCode::FAILURE;
        }
    }
    eprintln!(
        "rustcraft-headless: ran {} case(s), category {category}, wrote traces to {}",
        cases.len(),
        out.display()
    );
    ExitCode::SUCCESS
}