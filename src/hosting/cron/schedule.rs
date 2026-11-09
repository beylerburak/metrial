//! Cron expression (5 fields or an `@hourly`-style alias) to systemd `OnCalendar=` values.
//!
//! Every field is expanded to an explicit value set, so the output is always plain lists
//! (`*-*-* 02,14:00,30:00`). When both day-of-month and day-of-week are restricted, cron fires
//! when *either* matches while systemd would need both, so two `OnCalendar=` values come back.

use std::{collections::BTreeSet, io};

use crate::hosting::validate::invalid;

pub(super) const DOW: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const DOW_NAMES: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];
const MONTH_NAMES: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

/// Values of one field. `all` means every value of the field's range (renders as `*`).
pub(super) struct Field {
    pub values: BTreeSet<u32>,
    pub all: bool,
}

impl Field {
    fn render(&self) -> String {
        if self.all {
            return "*".into();
        }
        self.values
            .iter()
            .map(|v| format!("{v:02}"))
            .collect::<Vec<_>>()
            .join(",")
    }
}

/// The five expanded fields of a cron expression.
pub(super) struct Fields {
    pub minute: Field,
    pub hour: Field,
    pub dom: Field,
    pub month: Field,
    pub dow: Field,
}

/// Parses a 5-field expression or an `@hourly`-style alias into value sets.
pub(super) fn parse(expr: &str) -> io::Result<Fields> {
    let expr = expr.trim();
    let expanded = match expr {
        "@yearly" | "@annually" => "0 0 1 1 *",
        "@monthly" => "0 0 1 * *",
        "@weekly" => "0 0 * * 0",
        "@daily" | "@midnight" => "0 0 * * *",
        "@hourly" => "0 * * * *",
        "@reboot" => return Err(invalid("schedule", "@reboot is not supported")),
        other => other,
    };
    let parts: Vec<&str> = expanded.split_whitespace().collect();
    if parts.len() != 5 {
        return Err(invalid(
            "schedule",
            "expected 5 fields: minute hour day-of-month month day-of-week",
        ));
    }
    let minute = field(parts[0], 0, 59, &[], "minute")?;
    let hour = field(parts[1], 0, 23, &[], "hour")?;
    let dom = field(parts[2], 1, 31, &[], "day of month")?;
    let month = field(parts[3], 1, 12, &MONTH_NAMES, "month")?;
    let mut dow = field(parts[4], 0, 7, &DOW_NAMES, "day of week")?;
    // 7 is Sunday too.
    if dow.values.remove(&7) {
        dow.values.insert(0);
    }
    dow.all = dow.values.len() == 7;
    Ok(Fields {
        minute,
        hour,
        dom,
        month,
        dow,
    })
}

/// Parses `expr` and returns the `OnCalendar=` values (one, or two for the dom+dow case).
pub fn to_on_calendar(expr: &str) -> io::Result<Vec<String>> {
    let Fields {
        minute,
        hour,
        dom,
        month,
        dow,
    } = parse(expr)?;

    let time = format!("{}:{}:00", hour.render(), minute.render());
    let date = |days: &str| format!("*-{}-{days} {time}", month.render());
    let weekdays = dow
        .values
        .iter()
        .map(|d| DOW[*d as usize])
        .collect::<Vec<_>>()
        .join(",");
    Ok(match (dom.all, dow.all) {
        (_, true) => vec![date(&dom.render())],
        (true, false) => vec![format!("{weekdays} {}", date("*"))],
        // Cron semantics: day-of-month OR day-of-week.
        (false, false) => vec![date(&dom.render()), format!("{weekdays} {}", date("*"))],
    })
}

fn field(src: &str, min: u32, max: u32, names: &[&str], what: &str) -> io::Result<Field> {
    let bad = |why: &str| invalid(&format!("schedule {what}"), &format!("{src} ({why})"));
    // Day of week: `*` means 0-6 (7 is only an alias for Sunday).
    let star_max = if max == 7 { 6 } else { max };
    let mut values = BTreeSet::new();
    for item in src.split(',') {
        let (range, step) = match item.split_once('/') {
            Some((r, s)) => (r, s.parse::<u32>().map_err(|_| bad("bad step"))?),
            None => (item, 1),
        };
        if step == 0 || step > max {
            return Err(bad("step out of range"));
        }
        let (lo, hi) = if range == "*" {
            (min, star_max)
        } else if let Some((a, b)) = range.split_once('-') {
            (value(a, min, names)?, value(b, min, names)?)
        } else {
            let v = value(range, min, names)?;
            // `5/10` means from 5 to the end of the range, in steps.
            (v, if step > 1 { star_max } else { v })
        };
        if !(min..=max).contains(&lo) || !(min..=max).contains(&hi) || lo > hi {
            return Err(bad("out of range"));
        }
        values.extend((lo..=hi).step_by(step as usize));
    }
    let all = values.len() as u32 == star_max - min + 1;
    Ok(Field { values, all })
}

/// A number, or a name from `names` (index + `base`).
fn value(s: &str, base: u32, names: &[&str]) -> io::Result<u32> {
    let lower = s.to_ascii_lowercase();
    if let Some(i) = names.iter().position(|n| *n == lower) {
        return Ok(i as u32 + base);
    }
    if s.is_empty() || s.len() > 2 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return Err(invalid("schedule value", s));
    }
    Ok(s.parse().expect("1-2 ascii digits"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(e: &str) -> String {
        let v = to_on_calendar(e).unwrap();
        assert_eq!(v.len(), 1, "{e}: {v:?}");
        v.into_iter().next().unwrap()
    }

    #[test]
    fn simple_expressions() {
        assert_eq!(one("* * * * *"), "*-*-* *:*:00");
        assert_eq!(one("0 * * * *"), "*-*-* *:00:00");
        assert_eq!(one("30 2 * * *"), "*-*-* 02:30:00");
        assert_eq!(one("5 4 1 * *"), "*-*-01 04:05:00");
        assert_eq!(one("0 0 1 1 *"), "*-01-01 00:00:00");
        assert_eq!(one("  15   3  *  *  * "), "*-*-* 03:15:00");
    }

    #[test]
    fn lists_ranges_steps() {
        assert_eq!(one("0,30 * * * *"), "*-*-* *:00,30:00");
        assert_eq!(
            one("0 9-17 * * *"),
            "*-*-* 09,10,11,12,13,14,15,16,17:00:00"
        );
        assert_eq!(one("*/15 * * * *"), "*-*-* *:00,15,30,45:00");
        assert_eq!(one("0 */6 * * *"), "*-*-* 00,06,12,18:00:00");
        assert_eq!(one("10-20/5 * * * *"), "*-*-* *:10,15,20:00");
        assert_eq!(one("5/20 * * * *"), "*-*-* *:05,25,45:00");
        assert_eq!(one("0 8 1,15 * *"), "*-*-01,15 08:00:00");
        assert_eq!(one("0 0 * 1,6 *"), "*-01,06-* 00:00:00");
        assert_eq!(one("0 0 */10 * *"), "*-*-01,11,21,31 00:00:00");
    }

    #[test]
    fn full_ranges_collapse_to_star() {
        assert_eq!(one("0-59 0-23 * * *"), "*-*-* *:*:00");
        assert_eq!(one("0 0 1-31 1-12 0-6"), "*-*-* 00:00:00");
    }

    #[test]
    fn weekdays() {
        assert_eq!(one("0 9 * * 1-5"), "Mon,Tue,Wed,Thu,Fri *-*-* 09:00:00");
        assert_eq!(one("0 0 * * 0"), "Sun *-*-* 00:00:00");
        assert_eq!(one("0 0 * * 7"), "Sun *-*-* 00:00:00");
        assert_eq!(one("0 0 * * 5-7"), "Sun,Fri,Sat *-*-* 00:00:00");
        assert_eq!(one("0 0 * * mon,WED"), "Mon,Wed *-*-* 00:00:00");
        assert_eq!(one("0 0 * * 0-7"), "*-*-* 00:00:00");
    }

    #[test]
    fn month_names() {
        assert_eq!(one("0 0 1 jan,Jul *"), "*-01,07-01 00:00:00");
        assert_eq!(one("0 0 1 mar-may *"), "*-03,04,05-01 00:00:00");
    }

    #[test]
    fn aliases() {
        assert_eq!(one("@hourly"), "*-*-* *:00:00");
        assert_eq!(one("@daily"), "*-*-* 00:00:00");
        assert_eq!(one("@midnight"), "*-*-* 00:00:00");
        assert_eq!(one("@weekly"), "Sun *-*-* 00:00:00");
        assert_eq!(one("@monthly"), "*-*-01 00:00:00");
        assert_eq!(one("@yearly"), "*-01-01 00:00:00");
        assert_eq!(one("@annually"), "*-01-01 00:00:00");
        assert!(to_on_calendar("@reboot").is_err());
        assert!(to_on_calendar("@never").is_err());
    }

    #[test]
    fn dom_and_dow_are_or() {
        let v = to_on_calendar("0 0 13 * 5").unwrap();
        assert_eq!(v, vec!["*-*-13 00:00:00", "Fri *-*-* 00:00:00"]);
    }

    #[test]
    fn rejects_garbage() {
        for bad in [
            "",
            "* * * *",
            "* * * * * *",
            "60 * * * *",
            "* 24 * * *",
            "* * 0 * *",
            "* * 32 * *",
            "* * * 13 *",
            "* * * 0 *",
            "* * * * 8",
            "*/0 * * * *",
            "*/60 * * * *",
            "5-1 * * * *",
            "a * * * *",
            "1- * * * *",
            ", * * * *",
            "1,,2 * * * *",
            "* * * foo *",
            "* * * * funday",
            "1.5 * * * *",
            "-1 * * * *",
            "100 * * * *",
            "0 0 * * *; rm -rf /",
            "0 0 * * * \n 0 0 * * *",
        ] {
            assert!(to_on_calendar(bad).is_err(), "should reject {bad:?}");
        }
    }

    #[test]
    fn output_is_safe_for_unit_files() {
        for e in ["*/5 * * * *", "0 0 13 * 5", "@daily", "1,2,3 4 5 6 7"] {
            for line in to_on_calendar(e).unwrap() {
                assert!(
                    line.chars()
                        .all(|c| c.is_ascii_alphanumeric() || "*-:, ".contains(c)),
                    "{line}"
                );
            }
        }
    }
}
