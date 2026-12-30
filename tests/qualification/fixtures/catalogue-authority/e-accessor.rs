use protocol::messages::e_entity_69913_text_frame_codec::Message;

#[test]
fn required_transmit_and_tolerant_receive_keep_the_power_accessor() {
    let received = Message::parse(b"E -12.5\n").unwrap();
    assert_eq!(received.max_power().unwrap().as_str(), "-12.5");
    let transmit = Message::try_from(received).unwrap();
    assert_eq!(transmit.max_power().as_str(), "-12.5");
    assert_eq!(transmit.encode(), "E -12.5\n");

    let truncated = Message::parse(b"E\n").unwrap();
    assert!(truncated.max_power().is_none());
    assert!(Message::try_from(truncated).is_err());
}
