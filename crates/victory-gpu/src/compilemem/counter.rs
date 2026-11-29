//! Validate the private counter separately from the Windows call so a short
//! Wine response can be tested without Wine or a GPU.

pub(crate) const UNWRITTEN: usize = usize::MAX;

pub(crate) fn private_bytes(ok: bool, returned: u32, extended: u32, private: usize) -> Option<u64> {
    (ok && returned >= extended && private != UNWRITTEN).then_some(private as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_written_private_counter_in_a_full_response_is_measured() {
        assert_eq!(private_bytes(true, 72, 80, UNWRITTEN), None);
        assert_eq!(private_bytes(true, 72, 80, 4096), None);
        assert_eq!(private_bytes(true, 80, 80, UNWRITTEN), None);
        assert_eq!(private_bytes(false, 80, 80, 4096), None);
        assert_eq!(private_bytes(true, 80, 80, 4096), Some(4096));
        assert_eq!(private_bytes(true, 80, 80, 0), Some(0));
    }
}
