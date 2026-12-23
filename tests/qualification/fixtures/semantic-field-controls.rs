// SPDX-License-Identifier: Apache-2.0
//! Independent Revision F sender and receiver checks for the matched extraction.
use open_amip_standard_version_1_17_revision_f_messages::messages::{a_upper, c_lower, f, m};

#[test]
fn the_mute_key_is_required_for_sending_and_absent_on_a_short_received_frame() {
    assert!(m::Message::from_fields([]).is_err());
    assert!(m::Message::from_fields(["muteTime=15"]).is_err());
    let command = m::Message::new(None, m::TxMuteState::Muted).unwrap();
    assert_eq!(command.encode(), "M txMuteState=1\n");
    assert_eq!(m::Message::parse(b"M\n").unwrap().tx_mute_state(), None);
    assert_eq!(
        m::Message::parse(b"M txMuteState=0\n")
            .unwrap()
            .tx_mute_state(),
        Some(&m::TxMuteState::Unmuted)
    );
}

#[test]
fn a_required_position_and_an_optional_named_time_have_different_sender_rules() {
    assert!(a_upper::Message::from_fields([]).is_err());
    assert_eq!(a_upper::Message::parse(b"A\n").unwrap().interval(), None);
    assert_eq!(
        a_upper::Message::from_fields(["3"]).unwrap().encode(),
        "A 3\n"
    );
    assert_eq!(f::Message::new(None).unwrap().encode(), "F\n");
    assert_eq!(f::Message::parse(b"F\n").unwrap().time(), None);
    assert_eq!(
        f::Message::from_fields(["time=2.5"]).unwrap().encode(),
        "F time=2.5\n"
    );
}

#[test]
fn omitting_the_lowercase_scan_rate_yields_zero_and_preserves_four_epoch_positions() {
    let absent = c_lower::Message::from_fields(["1", "2", "3", "4"]).unwrap();
    assert!(absent.field_5().is_none());
    assert_eq!(absent.effective_field_5().to_string(), "0");
    assert_eq!(absent.encode(), "c 1 2 3 4\n");
    let explicit = c_lower::Message::parse(b"c 1 2 3 4 2\n").unwrap();
    assert_eq!(explicit.effective_field_5().to_string(), "2");
    assert!(c_lower::Message::parse(b"C 1 2 3 4 2\n").is_err());
}
