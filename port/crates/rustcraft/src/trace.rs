#![forbid(unsafe_code)]

//! Trace writer per ref/HARNESS.md §4: one line per tick,
//! `T<tick> <statehash> <blockchanges> <entityhash> <player>`.

use std::fmt::Write as _;

pub struct TraceWriter {
    out: String,
}

impl TraceWriter {
    pub fn new() -> Self {
        TraceWriter { out: String::new() }
    }

    pub fn line(&mut self, tick: u64, statehash: &str, blockchanges: &str, entityhash: &str, player: &str) {
        let _ = writeln!(self.out, "T{tick} {statehash} {blockchanges} {entityhash} {player}");
    }

    pub fn finish(self) -> String {
        self.out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format() {
        let mut w = TraceWriter::new();
        w.line(0, "ab", "none", "cd", "0,0,0,0,0,20,20,20");
        assert_eq!(w.finish(), "T0 ab none cd 0,0,0,0,0,20,20,20\n");
    }
}