// SPDX-License-Identifier: Apache-2.0
//! Independent byte vectors for the seven recovered Revision F codec scopes.

use revf::messages::*;

macro_rules! check_frame {
    ($test:ident, $module:ident, $fields:expr, $canonical:expr, $inbound:expr, $short:expr, $short_wire:expr, $wrong:expr) => {
        #[test]
        fn $test() {
            use $module::Message;
            let transmitted = Message::from_fields($fields).unwrap();
            assert_eq!(transmitted.canonical_wire().as_deref(), Some($canonical));
            let received = Message::parse($inbound).unwrap();
            assert_eq!(received.canonical_wire().as_deref(), Some($canonical));
            let short = Message::parse($short).unwrap();
            assert_eq!(short.canonical_wire().as_deref(), $short_wire);
            assert_eq!(Message::from_fields([]).is_ok(), $short_wire.is_some());
            assert!(Message::parse($wrong).is_err());
            assert!(Message::parse(&[0xff]).is_err());
        }
    };
}

check_frame!(
    modem_interval,
    a_entity_67506_text_frame_codec,
    ["5"],
    "A 5\n",
    b"A 0005 extension\r\n",
    b"A\n",
    None::<&str>,
    b"a 5\n"
);
check_frame!(
    antenna_interval,
    a_entity_91531_text_frame_codec,
    ["9"],
    "a 9\n",
    b"a\t0009 extension\r\n",
    b"a\n",
    None::<&str>,
    b"A 9\n"
);
check_frame!(
    expected_power,
    e_entity_69913_text_frame_codec,
    ["-12.5"],
    "E -12.5\n",
    b"E -0012.500 extension\r\n",
    b"E\n",
    None::<&str>,
    b"e -12.5\n"
);
check_frame!(
    find,
    f_entity_70212_text_frame_codec,
    ["time=4.125"],
    "F time=4.125\n",
    b"F\ttime=004.1250 extension=yes\r\n",
    b"F\n",
    Some("F\n"),
    b"f time=4.125\n"
);
check_frame!(
    maximum_skew,
    k_entity_75841_text_frame_codec,
    ["2.75", "0"],
    "K 2.75 0\n",
    b"K 002.750 0 extension\r\n",
    b"K\n",
    None::<&str>,
    b"k 2.75\n"
);
check_frame!(
    mute,
    m_entity_77189_text_frame_codec,
    ["txMuteState=1"],
    "M txMuteState=1\n",
    b"M txMuteState=1 extension=yes\r\n",
    b"M\n",
    None::<&str>,
    b"m txMuteState=1\n"
);
check_frame!(
    scan,
    c_entity_91782_text_frame_codec,
    ["1.5", "2.5", "3.5", "4.5", "0"],
    "c 1.5 2.5 3.5 4.5 0\n",
    b"c 01.50 02.50 03.50 04.50 0 extension\r\n",
    b"c\n",
    Some("c\n"),
    b"C 1.5 2.5 3.5 4.5 0\n"
);

#[test]
fn skew_optional_slot_still_uses_its_declared_decimal_type() {
    use k_entity_75841_text_frame_codec::Message;
    let message = Message::parse(b"K 2.75\n").unwrap();
    assert_eq!(message.effective_min_skew().to_string(), "0");
    assert!(Message::parse(b"K 2.75 extension\n").is_err());
}
