//! Unit tests for the parts of monitor identification that don't need real monitors.

use crate::monitor_config::wide_to_string;

#[test]
fn wide_text_ends_at_the_first_zero() {
    let mut buffer = [0; 32];
    for (slot, c) in buffer.iter_mut().zip(r"\\.\DISPLAY1".encode_utf16()) {
        *slot = c;
    }
    assert_eq!(wide_to_string(&buffer), r"\\.\DISPLAY1");
}

#[test]
fn leftovers_after_the_first_zero_are_ignored() {
    let buffer = [u16::from(b'a'), 0, u16::from(b'b')];
    assert_eq!(wide_to_string(&buffer), "a");
}

#[test]
fn full_buffer_without_a_zero_is_kept_whole() {
    let buffer = [u16::from(b'a'), u16::from(b'b')];
    assert_eq!(wide_to_string(&buffer), "ab");
}

#[test]
fn empty_buffer_gives_empty_text() {
    assert_eq!(wide_to_string(&[0; 4]), "");
}
