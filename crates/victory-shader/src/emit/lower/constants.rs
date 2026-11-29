//! `VICTORY_ONE_POOL_CONSTANTS`: constant buffers of tables read as raw bytes through their
//! slots' raw twins. A file of its own: `lower.rs` stands at the asset policy's 640 KiB a file.

use super::{Lower, RootType, Site, Source, V, Why};

impl Lower<'_> {
    /// With `VICTORY_ONE_POOL_CONSTANTS=1` ([`super::super::shader::constants_raw`]): the
    /// handle the constant buffer `src` is read through as raw bytes, or `None` to read it as
    /// a constant buffer, as before.
    ///
    /// The console takes a constant buffer wherever its bytes lie (on 16 bytes, by what the
    /// title's tables name: 10,380 of 11,130 a frame in the run of 2026-11-29, the rest on
    /// 256); the host's constant buffer views begin on 256. So the host copied every constant
    /// buffer a table names into memory of its own at every submission. A raw view begins on
    /// 16 bytes: read so, a constant buffer can be read where its bytes are in the host's copy
    /// of the title's buffer, with nothing copied (`victory-gpu`'s `draw.rs` and
    /// `HostHeap::constant_raw_at`).
    ///
    /// Only a constant buffer whose descriptor comes out of a table or the view heap, in
    /// every way the program takes to it: it is read through the raw twin of its slot
    /// ([`super::super::shader::raw_views`]), which the host makes a raw view of the same
    /// bytes; a twin's reads end where the view does, as a constant buffer's do. A root
    /// constant buffer, one built in the code, and one chosen between such and a table's stay
    /// constant buffers.
    ///
    /// (After renderer port 5 of this fork, 3920dc26, removed in 564b208 with the in-place
    /// memory it was made for; without that port's root half.)
    pub(super) fn constants_raw(&mut self, site: Site, src: &Source) -> Result<Option<V>, Why> {
        if !super::super::shader::constants_raw() || super::super::shader::raw_views() == 0 {
            return Ok(None);
        }
        let x = self.x;
        let scalar = &self.scalar;
        let through_heap = src.leaves().iter().all(|leaf| match leaf {
            Source::Loaded { load, .. } | Source::Fetched { load, .. } => scalar
                .get(load)
                .and_then(|a| x.native.layout.get(a.param))
                .is_some_and(|p| matches!(p.root, RootType::Table | RootType::ResourceHeap)),
            _ => false,
        });
        if !through_heap {
            return Ok(None);
        }
        // (Raw, so `raw_twin` gives the twin's index.)
        Ok(Some(self.handle(site, src, false, (11, 0))?))
    }
}
