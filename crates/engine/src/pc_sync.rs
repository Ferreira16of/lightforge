//! Sync with the PC without a mandatory cloud — step 1 prototype
//! (Lightforge, rodada 2 frente 6).
//!
//! The design is a ladder, and this module is only its first rung, on
//! purpose. The catalogue journal has no global ids, no logical clock and
//! no merge: two devices editing the same library through a synced folder
//! lose edits silently (the local `catalog.lock` cannot see the other
//! device). So:
//!
//! 1. **One writer at a time (this module).** A lease says which device may
//!    write the library; the other opens read-only and says who holds it.
//!    Handing over is an explicit act (finish on the PC → continue on the
//!    phone), the handoff package is a manifest of content keys + XMP +
//!    smart previews, and a stale lease (device lost/off) can only be
//!    taken over with the user's confirmation, never silently.
//! 2. **Smart previews on the phone** (design in
//!    `docs/lightforge-export-fotolivro-sync-camera.md`): the phone carries
//!    the catalogue + ~1 MB proxies, edits offline, originals move on
//!    demand over local Wi-Fi/USB. Still one writer; the lease travels.
//! 3. **Real merge** (future, catalogue work): global UUIDs, a logical
//!    clock per field, tombstones. Without it, "sync the JSON" is data
//!    loss waiting to happen, so it is not faked here.
//!
//! Everything here is pure data + decisions (no I/O): the transport —
//! USB cable, local Wi-Fi, a file the user carries — is the caller's job,
//! which is what makes "no mandatory cloud" true instead of a slogan.
//! Times are Unix seconds supplied by the caller, so the logic is testable
//! and a wrong device clock degrades to "ask the user", not to data loss.

use serde::{Deserialize, Serialize};

/// How long without a heartbeat before a lease is considered stale. Long
/// enough that a phone in a pocket overnight is not "lost" by morning
/// editing standards, short enough to recover a forgotten PC session the
/// same day. Stale never means free: takeover still asks the user.
pub const STALE_AFTER_SECS: i64 = 12 * 60 * 60;

/// Who may write a library right now. Persisted next to the catalogue and
/// carried in every handoff package.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WriterLease {
    /// Library identity (stable across devices; not a path).
    pub library_id: String,
    /// Device identity (stable per install; not a serial number).
    pub device_id: String,
    /// Human name for the read-only message ("PC do escritório", "celular").
    pub device_name: String,
    /// Lease generation: +1 on every handover/takeover. A package carrying
    /// an older epoch than the library's is refused, so replaying last
    /// week's handoff file cannot roll edits back.
    pub epoch: u64,
    /// When this device took the lease (Unix seconds).
    pub acquired_at: i64,
    /// Last heartbeat from the holder (Unix seconds).
    pub heartbeat_at: i64,
    /// The holder finished and handed over cleanly.
    pub released: bool,
}

/// What opening the library on this device may do.
#[derive(Clone, Debug, PartialEq)]
pub enum OpenDecision {
    /// This device holds the lease (or it was released to nobody): write.
    Write,
    /// Another device holds a live lease: open read-only and say who.
    ReadOnly { holder_name: String, since: i64 },
    /// Another device's lease is stale (or its clock is unbelievable):
    /// only the user may decide to take over, knowing unsynced edits on
    /// the other device would then conflict.
    TakeoverNeedsConfirm { holder_name: String, heartbeat_at: i64 },
}

impl WriterLease {
    /// A fresh lease for `device` taking over from `previous` (or starting
    /// a library's first lease when `previous` is `None`).
    pub fn take(library_id: &str, device_id: &str, device_name: &str, previous: Option<&WriterLease>, now: i64) -> Self {
        Self {
            library_id: library_id.into(),
            device_id: device_id.into(),
            device_name: device_name.into(),
            epoch: previous.map_or(1, |p| p.epoch.saturating_add(1)),
            acquired_at: now,
            heartbeat_at: now,
            released: false,
        }
    }

    /// The holder finished: the next device may write without asking.
    pub fn release(mut self, now: i64) -> Self {
        self.released = true;
        self.heartbeat_at = now;
        self
    }

    /// Decide what `device_id` may do at `now`.
    pub fn decide(&self, device_id: &str, now: i64) -> OpenDecision {
        if self.released || self.device_id == device_id {
            return OpenDecision::Write;
        }
        let age = now.saturating_sub(self.heartbeat_at);
        // A heartbeat from the future means a clock is wrong somewhere;
        // that is a reason to ask, not to trust either side.
        if age < -300 || age > STALE_AFTER_SECS {
            OpenDecision::TakeoverNeedsConfirm { holder_name: self.device_name.clone(), heartbeat_at: self.heartbeat_at }
        } else {
            OpenDecision::ReadOnly { holder_name: self.device_name.clone(), since: self.acquired_at }
        }
    }
}

/// One photo in a handoff package, keyed by content — never by local
/// catalogue id, which means nothing on the other device.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HandoffEntry {
    /// Content key of the original (the catalogue's content hash / key).
    pub content_key: String,
    /// Hash of the XMP sidecar packet as handed over, so the receiver can
    /// tell "same edits" from "edited since" without parsing it.
    pub xmp_hash: String,
    /// Smart-preview file name (content-addressed, see `crate::smart`),
    /// when the package carries one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smart_preview: Option<String>,
    /// Whether the original file itself is in the package. Step 1 handoffs
    /// usually carry originals (USB); step 2 carries previews only and
    /// fetches originals on demand.
    pub original_included: bool,
}

/// The manifest of one handoff: who is handing which library to whom,
/// under which lease epoch, with what inside. The package itself (a
/// folder, a zip, a local-network transfer) is transport; this is the
/// contract both sides check before touching a catalogue.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HandoffManifest {
    pub library_id: String,
    pub from_device_id: String,
    pub from_device_name: String,
    /// Lease epoch this handoff creates on the receiver.
    pub epoch: u64,
    pub created_at: i64,
    pub entries: Vec<HandoffEntry>,
}

/// Why a handoff package was refused before anything was applied.
#[derive(Clone, Debug, PartialEq)]
pub enum HandoffRefusal {
    /// The package is for a different library.
    WrongLibrary,
    /// The package is older than (or the same generation as) what this
    /// device already has: applying it would roll edits back.
    StaleEpoch { package: u64, current: u64 },
}

/// What the receiver still needs after comparing a manifest with what it
/// already has, by content key.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TransferPlan {
    /// Entries whose original must be copied (not here yet, or edits moved).
    pub copy_originals: Vec<String>,
    /// Entries whose XMP must be applied (photo here, edits differ).
    pub apply_xmp: Vec<String>,
    /// Entries already identical here: nothing to do (resumable handoffs
    /// re-send the manifest and skip these).
    pub already_here: usize,
}

impl HandoffManifest {
    /// Check the package may be applied to a library at `current_epoch`.
    pub fn check(&self, library_id: &str, current_epoch: u64) -> Result<(), HandoffRefusal> {
        if self.library_id != library_id {
            return Err(HandoffRefusal::WrongLibrary);
        }
        if self.epoch <= current_epoch {
            return Err(HandoffRefusal::StaleEpoch { package: self.epoch, current: current_epoch });
        }
        Ok(())
    }

    /// Plan the transfer against what the receiver has: `(content_key,
    /// xmp_hash)` pairs. Pure and resumable — interrupting a copy and
    /// re-planning yields only what is still missing.
    pub fn plan(&self, have: &[(String, String)]) -> TransferPlan {
        let mut plan = TransferPlan::default();
        for entry in &self.entries {
            match have.iter().find(|(key, _)| key == &entry.content_key) {
                None => plan.copy_originals.push(entry.content_key.clone()),
                Some((_, xmp)) if xmp != &entry.xmp_hash => plan.apply_xmp.push(entry.content_key.clone()),
                Some(_) => plan.already_here += 1,
            }
        }
        plan
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lease() -> WriterLease {
        WriterLease::take("lib-1", "pc", "PC do escritório", None, 1_000)
    }

    #[test]
    fn one_writer_at_a_time_and_clean_handover() {
        let pc = lease();
        assert_eq!(pc.decide("pc", 2_000), OpenDecision::Write);
        assert!(matches!(pc.decide("celular", 2_000), OpenDecision::ReadOnly { .. }));
        // finished on the PC: the phone writes without asking, epoch moves
        let released = pc.clone().release(3_000);
        assert_eq!(released.decide("celular", 3_100), OpenDecision::Write);
        let phone = WriterLease::take("lib-1", "celular", "celular", Some(&released), 3_100);
        assert_eq!(phone.epoch, pc.epoch + 1);
        assert!(matches!(phone.decide("pc", 3_200), OpenDecision::ReadOnly { .. }));
    }

    #[test]
    fn stale_or_unbelievable_leases_ask_the_user_never_steal() {
        let pc = lease();
        let later = 1_000 + STALE_AFTER_SECS + 1;
        assert!(matches!(pc.decide("celular", later), OpenDecision::TakeoverNeedsConfirm { .. }));
        // heartbeat from the future: a clock is wrong, ask
        assert!(matches!(pc.decide("celular", 0), OpenDecision::TakeoverNeedsConfirm { .. }));
        // the holder itself is never locked out by its own stale lease
        assert_eq!(pc.decide("pc", later), OpenDecision::Write);
    }

    #[test]
    fn handoff_checks_and_resumable_plan() {
        let manifest = HandoffManifest {
            library_id: "lib-1".into(),
            from_device_id: "pc".into(),
            from_device_name: "PC do escritório".into(),
            epoch: 5,
            created_at: 10_000,
            entries: vec![
                HandoffEntry { content_key: "a".into(), xmp_hash: "x1".into(), smart_preview: Some("aa.lcsp".into()), original_included: false },
                HandoffEntry { content_key: "b".into(), xmp_hash: "x2".into(), smart_preview: None, original_included: true },
                HandoffEntry { content_key: "c".into(), xmp_hash: "x3".into(), smart_preview: None, original_included: true },
            ],
        };
        assert!(manifest.check("lib-1", 4).is_ok());
        assert_eq!(manifest.check("outra", 4), Err(HandoffRefusal::WrongLibrary));
        assert_eq!(manifest.check("lib-1", 5), Err(HandoffRefusal::StaleEpoch { package: 5, current: 5 }));
        // receiver has a (same edits) and b (older edits); c is new
        let have = vec![("a".to_string(), "x1".to_string()), ("b".to_string(), "x-old".to_string())];
        let plan = manifest.plan(&have);
        assert_eq!(plan.copy_originals, ["c"]);
        assert_eq!(plan.apply_xmp, ["b"]);
        assert_eq!(plan.already_here, 1);
        // manifest survives JSON round-trip (it travels as a file)
        let json = serde_json::to_string(&manifest).unwrap();
        assert_eq!(serde_json::from_str::<HandoffManifest>(&json).unwrap(), manifest);
    }
}
