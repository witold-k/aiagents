// SPDX-License-Identifier: Apache-2.0\n
use protocol::{Decimal, UnsignedInteger};
#[test]
fn sender_state_and_receiver_tolerance() {
    let state = mute::TxMuteState::Muted;
    let message = mute::Message::new(None, state).unwrap();
    assert_eq!(message.encode(), "M txMuteState=1\n");
    assert_eq!(message.tx_mute_state(), &state);
    let incoming = mute::Message::parse(b"M txMuteState=0\n").unwrap();
    assert_eq!(incoming.tx_mute_state(), Some(&mute::TxMuteState::Unmuted));
    let short = mute::Message::parse(b"M\n").unwrap();
    assert!(short.tx_mute_state().is_none());
    assert!(mute::Message::try_from(short).is_err());
    assert!(mute::Message::parse(b"M txMuteState=enable\n").is_err());
}
#[test]
fn two_independent_sparse_frequency_families_use_shared_exact_numbers() {
    let big: UnsignedInteger = "123456789012345678901234567890123456789".parse().unwrap();
    let value: Decimal = "12345.001".parse().unwrap();
    let message = frequency::Message::new(
        1i64.into(),
        2i64.into(),
        [(big.clone(), value.clone())].into(),
        [("2".parse().unwrap(), 3i64.into())].into(),
    )
    .unwrap();
    let expected = "B 1 2 rx123456789012345678901234567890123456789=12345.001 tx2=3\n";
    assert_eq!(message.encode(), expected);
    let decoded = frequency::Message::parse(expected.as_bytes()).unwrap();
    assert_eq!(decoded.rx().get(&big), Some(&value));
    assert!(frequency::Message::parse(b"B 1 2 tx2=1 tx02=2\n").is_err());
}
#[test]
fn polarized_families_retain_their_own_enum_types() {
    use polarization::{Rx, Tx};
    let msg = polarization::Message::new(
        PrimaryRx::H,
        PrimaryTx::V,
        [("3".parse().unwrap(), Rx::L)].into(),
        [("5".parse().unwrap(), Tx::R)].into(),
    )
    .unwrap();
    assert_eq!(msg.encode(), "P H V rx3=L tx5=R\n");
    assert_eq!(
        polarization::Message::parse(b"P H V tx5=R rx3=L\n")
            .unwrap()
            .rx()
            .get(&"3".parse::<UnsignedInteger>().unwrap()),
        Some(&Rx::L)
    );
    assert!(polarization::Message::parse(b"P H V rx2=X\n").is_err());
    assert!(polarization::Message::parse(b"P H V rx2=L rx2=H\n").is_err());
}
#[test]
fn lowercase_interval_preserves_wire_identity() {
    let msg = interval::Message::new(60i64.into()).unwrap();
    assert_eq!(msg.encode(), "a 60\n");
    assert!(interval::Message::parse(b"A 60\n").is_err());
}
#[test]
fn epoch_fields_preserve_precision_and_the_rate_distinguishes_omission_from_zero() {
    let first: Decimal = "1234567890.125".parse().unwrap();
    let event =
        timing::Message::new(first.clone(), 2i64.into(), 3i64.into(), 4i64.into(), None).unwrap();
    assert_eq!(event.encode(), "c 1234567890.125 2 3 4\n");
    assert_eq!(event.field_1(), &first);
    assert!(event.field_5().is_none());
    assert_eq!(event.effective_field_5(), 0i64.into());
    assert_eq!(timing::UNITS, &[None, None, None, None, Some("Hertz")]);
    let explicit = timing::Message::parse(b"c 1234567890.125 2 3 4 0\n").unwrap();
    assert_eq!(explicit.field_5(), Some(&0i64.into()));
    assert_eq!(
        timing::Message::try_from(explicit).unwrap().encode(),
        "c 1234567890.125 2 3 4 0\n"
    );
    let short = timing::Message::parse(b"c 1234567890.125\n").unwrap();
    assert_eq!(short.field_1(), Some(&first));
    assert!(short.field_2().is_none());
    assert!(timing::Message::try_from(short).is_err());
    assert!(timing::Message::parse(b"c 1 2 3 4 0.5\n").is_err());
}
