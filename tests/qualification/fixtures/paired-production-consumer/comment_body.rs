// SPDX-License-Identifier: Apache-2.0

use protocol::messages::a_entity_67506_text_frame_codec::Message;

#[test]
fn empty_valid_and_invalid_comment_bodies_in_the_frozen_parser() {
    for frame in [b"A 10\n".as_slice(), b"A 10 #x\n", b"A 10 # \n"] {
        assert!(Message::parse(frame).is_ok(), "{frame:?}");
    }
    for frame in [b"A 10 #\x01\n".as_slice(), b"A 10 #\x7f\n", b"A 10 #\xff\n"] {
        assert!(Message::parse(frame).is_err(), "{frame:?}");
    }
    let empty_accepted = match std::env::var("QUALIFICATION_HISTORY").as_deref() {
        Ok("D8" | "D9-corrected") => false,
        Ok("D9") => true,
        _ => panic!("Select D8, D9 or the D9-corrected candidate"),
    };
    assert_eq!(Message::parse(b"A 10 #\n").is_ok(), empty_accepted);
}
