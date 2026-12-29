//! The performance profiles of an Acer Nitro: what the firmware's numbers mean, and the few words the shell and its
//! helper exchange. The firmware only answers administrators, so a small helper asks it on the shell's behalf.

/// Where the helper listens.
pub const PIPE: &str = r"\\.\pipe\smooth-nitro";
/// No question is longer than this, in bytes.
pub const LONGEST_ASK: usize = 32;
/// And no answer than this.
pub const LONGEST_ANSWER: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    Eco,
    Quiet,
    Balanced,
    Performance,
}
impl Profile {
    /// From the calmest to the fastest.
    pub const ALL: [Profile; 4] = [Profile::Eco, Profile::Quiet, Profile::Balanced, Profile::Performance];

    /// The firmware's number for it.
    pub fn id(self) -> u8 {
        match self {
            Profile::Quiet => 0,
            Profile::Balanced => 1,
            Profile::Performance => 4,
            Profile::Eco => 6,
        }
    }
    pub fn from_id(id: u8) -> Option<Profile> {
        Self::ALL.into_iter().find(|p| p.id() == id)
    }
    fn word(self) -> &'static str {
        match self {
            Profile::Eco => "eco",
            Profile::Quiet => "quiet",
            Profile::Balanced => "balanced",
            Profile::Performance => "performance",
        }
    }
    fn from_word(w: &str) -> Option<Profile> {
        Self::ALL.into_iter().find(|p| p.word() == w)
    }
    /// The profiles in the firmware's set, where each has the bit of its number.
    pub fn in_set(bits: u8) -> Vec<Profile> {
        Self::ALL.into_iter().filter(|p| bits >> p.id() & 1 == 1).collect()
    }
}

/// What the shell can ask for. There is deliberately nothing here that touches the fans.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Status,
    Set(Profile),
}
impl Ask {
    pub fn text(self) -> String {
        match self {
            Ask::Status => "status".into(),
            Ask::Set(p) => format!("profile {}", p.word()),
        }
    }
    /// Anything that is not exactly one of the questions is none.
    pub fn parse(b: &[u8]) -> Option<Ask> {
        if b.len() > LONGEST_ASK {
            return None;
        }
        match std::str::from_utf8(b).ok()? {
            "status" => Some(Ask::Status),
            s => Profile::from_word(s.strip_prefix("profile ")?).map(Ask::Set),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reading {
    /// `None` when the firmware is in one we do not know.
    pub profile: Option<Profile>,
    pub can: Vec<Profile>,
    /// °C. The graphics chip has none while it sleeps.
    pub cpu: Option<u16>,
    pub gpu: Option<u16>,
    /// Turns per minute; 0 is a fan that stands still.
    pub cpu_fan: Option<u16>,
    pub gpu_fan: Option<u16>,
}
impl Reading {
    pub fn text(&self) -> String {
        let mut s = String::from("ok");
        if let Some(p) = self.profile {
            s += &format!(" profile={}", p.word());
        }
        s += &format!(" can={}", self.can.iter().map(|p| p.word()).collect::<Vec<_>>().join(","));
        for (k, v) in [("cpu", self.cpu), ("gpu", self.gpu), ("cpu_fan", self.cpu_fan), ("gpu_fan", self.gpu_fan)] {
            if let Some(v) = v {
                s += &format!(" {k}={v}");
            }
        }
        s
    }
    /// `None` for an error and for anything that does not look like an answer.
    pub fn parse(b: &[u8]) -> Option<Reading> {
        let s = std::str::from_utf8(b).ok()?;
        let mut words = s.split(' ');
        if b.len() > LONGEST_ANSWER || words.next() != Some("ok") {
            return None;
        }
        let mut r = Reading::default();
        for w in words {
            let (k, v) = w.split_once('=')?;
            match k {
                "profile" => r.profile = Some(Profile::from_word(v)?),
                "can" => r.can = v.split(',').filter(|x| !x.is_empty()).map(Profile::from_word).collect::<Option<_>>()?,
                "cpu" => r.cpu = Some(v.parse().ok()?),
                "gpu" => r.gpu = Some(v.parse().ok()?),
                "cpu_fan" => r.cpu_fan = Some(v.parse().ok()?),
                "gpu_fan" => r.gpu_fan = Some(v.parse().ok()?),
                // A newer helper may know more.
                _ => {}
            }
        }
        Some(r)
    }
}

/// The numbers the firmware takes and gives, as the Linux driver `acer-wmi` has them.
pub mod firmware {
    pub const PROFILE: u32 = 0x0B;
    pub const PROFILES: u32 = 0x0A;
    pub const CPU: u32 = 0x0101;
    pub const GPU: u32 = 0x0A01;
    pub const CPU_FAN: u32 = 0x0201;
    pub const GPU_FAN: u32 = 0x0601;

    /// What to write to choose a profile.
    pub fn choose(p: super::Profile) -> u64 {
        PROFILE as u64 | (p.id() as u64) << 8
    }
    /// The lowest byte says whether it worked, 0 for yes. The value comes after it.
    pub fn setting(answer: u64) -> Option<u8> {
        (answer & 0xFF == 0).then_some((answer >> 8) as u8)
    }
    pub fn sensor(answer: u64) -> Option<u16> {
        (answer & 0xFF == 0).then_some((answer >> 8) as u16)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_of_a_real_laptop() {
        // A Nitro ANV15-51 with BIOS 1.60.
        assert_eq!(firmware::setting(0x100).and_then(Profile::from_id), Some(Profile::Balanced));
        assert_eq!(firmware::setting(0x5300).map(Profile::in_set), Some(Profile::ALL.to_vec()));
        assert_eq!([0x4800, 0x113900, 0xFAF00, 0].map(firmware::sensor), [Some(72), Some(4409), Some(4015), Some(0)]);
        assert_eq!((firmware::setting(0x101), firmware::sensor(0x4801)), (None, None));
    }
    #[test]
    fn what_is_written() {
        assert_eq!(Profile::ALL.map(firmware::choose), [0x60B, 0x0B, 0x10B, 0x40B]);
        // Turbo and the unknown ones are never offered.
        assert_eq!([2, 3, 5, 7, 255].map(Profile::from_id), [None; 5]);
    }
    #[test]
    fn questions() {
        for a in [Ask::Status].into_iter().chain(Profile::ALL.map(Ask::Set)) {
            assert!(a.text().len() <= LONGEST_ASK);
            assert_eq!(Ask::parse(a.text().as_bytes()), Some(a));
        }
        for bad in ["", "Status", "status ", "status\n", "status\0", "profile", "profile ", "profile turbo", "profile 5", "profile eco eco", "fan max"] {
            assert_eq!(Ask::parse(bad.as_bytes()), None, "{bad:?}");
        }
        assert_eq!(Ask::parse(&[0xFF; 8]), None);
        assert_eq!(Ask::parse(&[b's'; 4096]), None);
    }
    #[test]
    fn readings() {
        let full = Reading { profile: Some(Profile::Eco), can: Profile::ALL.to_vec(), cpu: Some(65535), gpu: Some(65535), cpu_fan: Some(65535), gpu_fan: Some(65535) };
        assert!(full.text().len() <= LONGEST_ANSWER);
        for r in [full, Reading::default(), Reading { cpu: Some(59), cpu_fan: Some(0), ..Default::default() }] {
            assert_eq!(Reading::parse(r.text().as_bytes()), Some(r));
        }
        assert_eq!(Reading::parse(b"ok can= tomorrow=1"), Some(Reading::default()));
        for bad in ["", "error", "okay", "ok cpu", "ok cpu=", "ok cpu=-1", "ok cpu=70000", "ok profile=turbo", "ok can=eco,turbo"] {
            assert_eq!(Reading::parse(bad.as_bytes()), None, "{bad:?}");
        }
    }
}
