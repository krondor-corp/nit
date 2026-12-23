//! A profile's schedules: what nit says to its standing worker by the
//! clock.
//!
//! ```toml
//! [[profiles.krondor.schedules]]
//! name = "deps"
//! cron = "0 6 * * 1"                       # minute hour day month weekday
//! prompt = "Check for outdated dependencies."
//! # prompt_file = "~/.config/nit/deps.md"  # in place of prompt; read at each run
//! ```
//!
//! There is one kind. When a schedule is due, nit says its prompt to the
//! profile's standing worker, which has what earlier runs did in its
//! context. Times are the host's own.

use std::fmt;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::names::ScheduleName;

/// A schedule as the file has it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ScheduleEntry {
    pub name: ScheduleName,
    pub cron: String,
    #[serde(default)]
    pub prompt: Option<String>,
    #[serde(default)]
    pub prompt_file: Option<PathBuf>,
}

/// Something said to a profile's standing worker by the clock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Schedule {
    pub(super) name: ScheduleName,
    pub(super) cron: Cron,
    pub(super) prompt: Prompt,
}

/// What a schedule says: written in the config, or read from a file at
/// each run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Prompt {
    Text(String),
    File(PathBuf),
}

impl Schedule {
    /// What it is called: letters, digits, `-` and `_`, and its
    /// profile's only one of that name.
    pub fn name(&self) -> &ScheduleName {
        &self.name
    }

    pub fn cron(&self) -> &Cron {
        &self.cron
    }

    pub fn prompt(&self) -> &Prompt {
        &self.prompt
    }
}

impl ScheduleEntry {
    /// The schedule, or what is wrong with it. `full` gives a path in
    /// full, or says why it can't.
    pub fn check(
        &self,
        full: &dyn Fn(&Path) -> Result<PathBuf, String>,
    ) -> Result<Schedule, String> {
        let prompt = match (&self.prompt, &self.prompt_file) {
            (Some(text), None) if !text.trim().is_empty() => Prompt::Text(text.clone()),
            (None, Some(file)) => Prompt::File(full(file)?),
            _ => {
                return Err(
                    "give what it says as `prompt`, or as a `prompt_file`, not both".to_string(),
                )
            }
        };
        Ok(Schedule {
            name: self.name.clone(),
            cron: Cron::parse(&self.cron)?,
            prompt,
        })
    }
}

/// When a schedule is due, as cron writes it: five fields (minute, hour,
/// day of the month, month, day of the week), each `*`, a number, a
/// range (`1-5`), a list (`1,15`), or any of those every so many
/// (`*/15`, `8-18/2`). Sunday is `0` or `7`. As in cron, when both days
/// are restricted, either one matching is enough.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cron {
    written: String,
    minutes: Field,
    hours: Field,
    days: Field,
    months: Field,
    weekdays: Field,
}

/// One field: which of its values match, and whether it was `*`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Field {
    any: bool,
    /// Bit `n` set: `n` matches.
    values: u64,
}

/// A minute, as the host's clock has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Minute {
    pub minute: u32,
    pub hour: u32,
    /// Of the month, from 1.
    pub day: u32,
    /// From 1.
    pub month: u32,
    /// From Sunday, 0.
    pub weekday: u32,
}

impl Cron {
    pub fn parse(raw: &str) -> Result<Self, String> {
        let fields: Vec<&str> = raw.split_whitespace().collect();
        let [minutes, hours, days, months, weekdays] = fields.as_slice() else {
            return Err(format!(
                "cron `{raw}` has {} fields: it takes five (minute hour day month weekday)",
                fields.len()
            ));
        };
        let field = |text: &str, what: &str, low: u32, high: u32| {
            Field::parse(text, low, high)
                .map_err(|why| format!("cron `{raw}`: the {what} `{text}` {why}"))
        };
        let mut weekdays = field(weekdays, "weekday", 0, 7)?;
        // Sunday, written either way.
        if weekdays.values & (1 << 7) != 0 {
            weekdays.values |= 1;
        }
        Ok(Self {
            written: fields.join(" "),
            minutes: field(minutes, "minute", 0, 59)?,
            hours: field(hours, "hour", 0, 23)?,
            days: field(days, "day", 1, 31)?,
            months: field(months, "month", 1, 12)?,
            weekdays,
        })
    }

    /// Whether it is due at `at`.
    pub fn is_due(&self, at: Minute) -> bool {
        let day = match (self.days.any, self.weekdays.any) {
            (false, false) => self.days.has(at.day) || self.weekdays.has(at.weekday),
            _ => self.days.has(at.day) && self.weekdays.has(at.weekday),
        };
        day && self.minutes.has(at.minute) && self.hours.has(at.hour) && self.months.has(at.month)
    }
}

impl fmt::Display for Cron {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.written)
    }
}

impl Field {
    fn parse(text: &str, low: u32, high: u32) -> Result<Self, String> {
        let within = |raw: &str| match raw.parse::<u32>() {
            Ok(n) if (low..=high).contains(&n) => Ok(n),
            _ => Err(format!("is not {low} to {high}")),
        };
        let mut values = 0u64;
        for part in text.split(',') {
            let (span, every) = match part.split_once('/') {
                Some((span, every)) => match every.parse::<u32>() {
                    Ok(every) if every > 0 => (span, every),
                    _ => return Err("has a step that is not a number above 0".to_string()),
                },
                None => (part, 1),
            };
            let (from, to) = match (span, span.split_once('-')) {
                ("*", _) => (low, high),
                (_, Some((from, to))) => (within(from)?, within(to)?),
                // `5/15` is from 5 on, as cron reads it.
                (one, None) if part.contains('/') => (within(one)?, high),
                (one, None) => (within(one)?, within(one)?),
            };
            if from > to {
                return Err("is a range that ends before it starts".to_string());
            }
            for value in (from..=to).step_by(every as usize) {
                values |= 1 << value;
            }
        }
        // As in cron, a field that begins with `*` is not a restriction
        // on the day, with a step or without: `*/2` in the day of the
        // month does not turn a weekday into "either".
        Ok(Self {
            any: text.starts_with('*'),
            values,
        })
    }

    fn has(&self, value: u32) -> bool {
        self.values & (1 << value) != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(weekday: u32, day: u32, month: u32, hour: u32, minute: u32) -> Minute {
        Minute {
            minute,
            hour,
            day,
            month,
            weekday,
        }
    }

    #[test]
    fn a_schedule_is_due_in_the_minutes_its_cron_names() {
        let mondays = Cron::parse("0 6 * * 1").unwrap();
        assert!(mondays.is_due(at(1, 21, 12, 6, 0)));
        assert!(!mondays.is_due(at(1, 21, 12, 6, 1)));
        assert!(!mondays.is_due(at(2, 22, 12, 6, 0)));

        let often = Cron::parse("*/15 8-18/2 * 1,6-8 *").unwrap();
        assert!(often.is_due(at(3, 9, 7, 10, 45)));
        assert!(!often.is_due(at(3, 9, 7, 11, 45)));
        assert!(!often.is_due(at(3, 9, 2, 10, 45)));
        assert!(!often.is_due(at(3, 9, 7, 10, 50)));

        // Sunday is 0 or 7, and a step from a number runs to the end.
        assert!(Cron::parse("0 0 * * 7").unwrap().is_due(at(0, 4, 1, 0, 0)));
        let from = Cron::parse("5/20 * * * *").unwrap();
        assert!(from.is_due(at(0, 1, 1, 0, 45)));
        assert!(!from.is_due(at(0, 1, 1, 0, 0)));
    }

    #[test]
    fn with_both_days_restricted_either_one_matching_is_enough_as_in_cron() {
        let either = Cron::parse("0 9 13 * 5").unwrap();
        assert!(either.is_due(at(5, 20, 3, 9, 0)));
        assert!(either.is_due(at(2, 13, 3, 9, 0)));
        assert!(!either.is_due(at(2, 14, 3, 9, 0)));
    }

    #[test]
    fn a_starred_day_with_a_step_still_leaves_the_other_day_to_decide() {
        let mondays = Cron::parse("0 9 */1 * 1").unwrap();
        assert!(mondays.is_due(at(1, 21, 12, 9, 0)));
        assert!(!mondays.is_due(at(2, 22, 12, 9, 0)));
        let odd_mondays = Cron::parse("0 9 */2 * 1").unwrap();
        assert!(odd_mondays.is_due(at(1, 21, 12, 9, 0)));
        assert!(!odd_mondays.is_due(at(1, 28, 12, 9, 0)));
    }

    #[test]
    fn a_cron_nit_can_t_read_is_refused_saying_which_field() {
        let said = |raw: &str| Cron::parse(raw).unwrap_err();
        assert!(
            said("0 6 * *").contains("has 4 fields"),
            "{}",
            said("0 6 * *")
        );
        assert!(said("61 * * * *").contains("the minute `61` is not 0 to 59"));
        assert!(said("0 6 * * mon").contains("the weekday `mon` is not 0 to 7"));
        assert!(said("*/0 * * * *").contains("a step that is not a number above 0"));
        assert!(said("0 9-5 * * *").contains("ends before it starts"));
    }
}
