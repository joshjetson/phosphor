//! The numbers a pattern's operators take — `*1.5`, `!3`, `(3,8,2)` — read
//! for [`super::parse`], each refused at its column when it will not do.

use super::euclid::MAX_STEPS as MAX_EUCLID_STEPS;
use super::parse::{Node, Parser, MAX_FACTOR};
use super::rat::Rat;
use super::PatternError;

impl Parser<'_> {
    /// `(hits,steps[,rotation])`, after its `(` at `col`.
    pub(super) fn euclid(&mut self, node: Node, col: usize) -> Result<Node, PatternError> {
        let hint = Some("like bd(3,8) or bd(3,8,2)");
        let mut nums = Vec::new();
        // Strudel's negative hits: the rhythm's gaps play instead.
        let mut invert = false;
        loop {
            self.skip_space();
            let here = self.col();
            if nums.is_empty() && self.peek() == Some('-') && self.digit_after() {
                invert = true;
                self.at += 1;
            }
            if !self.peek().is_some_and(|c| c.is_ascii_digit()) {
                return Err(self.err(if nums.is_empty() { col } else { here }, "`(` needs two or three numbers", hint));
            }
            nums.push(self.whole(here, "a rhythm takes whole numbers", 0, i64::from(u32::MAX))? as u32);
            self.skip_space();
            match self.peek() {
                Some(',') if nums.len() < 3 => self.at += 1,
                Some(')') if nums.len() >= 2 => {
                    self.at += 1;
                    break;
                }
                None => return Err(self.err(col, "`(` is never closed", hint)),
                _ => return Err(self.err(self.col(), "`(` needs two or three numbers", hint)),
            }
        }
        let (hits, steps) = (nums[0], nums[1]);
        if steps == 0 || steps > MAX_EUCLID_STEPS {
            return Err(self.err(col, format!("a rhythm has 1 to {MAX_EUCLID_STEPS} steps"), hint));
        }
        if hits > steps {
            return Err(self.err(col, format!("{hits} hits won't fit in {steps} steps"), hint));
        }
        let rotation = nums.get(2).map_or(0, |r| r % steps);
        Ok(Node::Euclid(Box::new(node), super::euclid::rhythm(hits, steps, rotation, invert), steps))
    }

    /// The digits (and one decimal point) at the cursor, and their column.
    pub(super) fn number_text(&mut self) -> (String, usize) {
        let col = self.col();
        let start = self.at;
        let mut dot = false;
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() || (c == '.' && !dot && self.digit_after()) {
                dot |= c == '.';
                self.at += 1;
            } else {
                break;
            }
        }
        (self.chars[start..self.at].iter().collect(), col)
    }

    /// A positive factor after `op` at `col`: `2`, `1.5`, `0.25`.
    pub(super) fn factor(&mut self, col: usize, op: char) -> Result<Rat, PatternError> {
        let hint = Some(match op {
            '*' => "like hh*4",
            '/' => "like bd/2",
            _ => "like bd@3",
        });
        if !self.peek().is_some_and(|c| c.is_ascii_digit()) {
            return Err(self.err(col, format!("`{op}` needs a number after it"), hint));
        }
        let (text, _) = self.number_text();
        let (whole, frac) = text.split_once('.').unwrap_or((&text, ""));
        if frac.len() > 3 || whole.len() > 4 {
            return Err(self.err(col, format!("`{op}{text}` is too fine"), hint));
        }
        let den = 10i128.pow(frac.len() as u32);
        let num = format!("{whole}{frac}").parse::<i128>().unwrap_or(0);
        match Rat::new(num, den) {
            Some(r) if r.is_positive() && r <= Rat::int(MAX_FACTOR) => Ok(r),
            Some(r) if r.is_positive() => Err(self.err(col, format!("`{op}{text}` is past {MAX_FACTOR}"), hint)),
            _ => Err(self.err(col, format!("`{op}0` would play nothing"), hint)),
        }
    }

    /// A whole number from `lo` to `hi` at the cursor.
    pub(super) fn whole(&mut self, col: usize, what: &str, lo: i64, hi: i64) -> Result<i64, PatternError> {
        let (text, _) = self.number_text();
        match text.parse::<i64>() {
            Ok(n) if (lo..=hi).contains(&n) => Ok(n),
            _ => {
                let range = format!("{lo} to {hi}");
                Err(self.err(col, what.to_string(), (hi <= 999).then_some(range.as_str())))
            }
        }
    }
}
