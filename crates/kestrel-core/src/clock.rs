//! Each account's own clock: routines ("Fridays at 9:00") and the initiative engine's
//! daytime window follow the time zone of the person's device, not the server's.

use crate::realms::RealmStore;
use chrono::{Local, NaiveDateTime, TimeZone};
use chrono_tz::Tz;

/// A time zone: the person's (IANA name from their device), or the machine's own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Zone {
    Machine,
    Named(Tz),
}

impl Zone {
    pub fn parse(name: &str) -> Option<Zone> {
        name.trim().parse::<Tz>().ok().map(Zone::Named)
    }

    /// Wall-clock time at `ms`.
    pub fn wall(self, ms: i64) -> Option<NaiveDateTime> {
        match self {
            Zone::Machine => Local
                .timestamp_millis_opt(ms)
                .single()
                .map(|d| d.naive_local()),
            Zone::Named(tz) => tz
                .timestamp_millis_opt(ms)
                .single()
                .map(|d| d.naive_local()),
        }
    }

    /// The instant a wall-clock time happens (the earlier one when clocks go back).
    pub fn instant(self, wall: NaiveDateTime) -> Option<i64> {
        match self {
            Zone::Machine => Local
                .from_local_datetime(&wall)
                .earliest()
                .map(|d| d.timestamp_millis()),
            Zone::Named(tz) => tz
                .from_local_datetime(&wall)
                .earliest()
                .map(|d| d.timestamp_millis()),
        }
    }

    pub fn now_wall(self) -> NaiveDateTime {
        self.wall(crate::realms::now_ms())
            .unwrap_or_else(|| Local::now().naive_local())
    }
}

impl RealmStore {
    /// This account's time zone (set from its device), else the machine's.
    pub fn zone(&self) -> Zone {
        self.setting("account.tz")
            .ok()
            .flatten()
            .and_then(|n| Zone::parse(&n))
            .unwrap_or(Zone::Machine)
    }

    /// Save the device's time zone (an IANA name like "America/Los_Angeles").
    pub fn set_zone(&self, name: &str) -> Result<bool, crate::realms::RealmError> {
        if Zone::parse(name).is_none() {
            return Err(crate::realms::RealmError::Invalid(format!(
                "“{name}” isn't a time zone."
            )));
        }
        let changed = self.setting("account.tz")?.as_deref() != Some(name.trim());
        if changed {
            self.set_setting("account.tz", name.trim())?;
        }
        Ok(changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_zones_round_trip() {
        let z = Zone::parse("America/New_York").unwrap();
        let wall = chrono::NaiveDate::from_ymd_opt(2030, 1, 10)
            .unwrap()
            .and_hms_opt(9, 0, 0)
            .unwrap();
        let ms = z.instant(wall).unwrap();
        assert_eq!(z.wall(ms).unwrap(), wall);
        // 9:00 in New York is 14:00 UTC in January.
        assert_eq!(
            chrono::DateTime::from_timestamp_millis(ms)
                .unwrap()
                .format("%H:%M")
                .to_string(),
            "14:00"
        );
        assert!(Zone::parse("Mars/Olympus").is_none());
        let s = RealmStore::in_memory().unwrap();
        assert_eq!(s.zone(), Zone::Machine);
        assert!(s.set_zone("Europe/Paris").unwrap());
        assert!(!s.set_zone("Europe/Paris").unwrap());
        assert_eq!(s.zone(), Zone::parse("Europe/Paris").unwrap());
        assert!(s.set_zone("nope").is_err());
    }
}
