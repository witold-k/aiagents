mod tests {
    use protocol::messages::r_lower::{Integer, Message, ReferenceUsedBy};

    #[test]
    fn original_frame_and_the_three_documented_reference_targets() {
        for (target, expected) in [
            (ReferenceUsedBy::Rx, b"r 10 R\n"),
            (ReferenceUsedBy::Tx, b"r 10 T\n"),
            (ReferenceUsedBy::Both, b"r 10 B\n"),
        ] {
            let tx = Message::new(Integer::from(10i128), target).unwrap();
            assert_eq!(tx.encode().as_bytes(), expected);
            assert_eq!(
                Message::try_from(Message::parse(expected).unwrap()).unwrap(),
                tx
            );
        }
        let example = b"r 10 B # reference frequency required for BUC and LNB.\n";
        assert_eq!(
            Message::parse(example).unwrap().canonical_wire().unwrap(),
            "r 10 B\n"
        );
    }

    #[test]
    fn receive_tolerance_and_mandatory_transmit_operands() {
        assert!(Message::from_fields(["10"]).is_err());
        assert!(Message::from_fields(["10", "b"]).is_err());
        assert!(Message::from_fields(["10", "X"]).is_err());
        assert!(Message::from_fields(["10.2", "B"]).is_err());
        let short = Message::parse(b"r 10\n").unwrap();
        assert!(Message::try_from(short).is_err());
        assert_eq!(
            Message::parse(b"r 10 B extra\n")
                .unwrap()
                .canonical_wire()
                .unwrap(),
            "r 10 B\n"
        );
        assert!(Message::parse(b"R 10 B\n").is_err());
    }

    #[test]
    fn short_receive_preserves_absence_and_never_shifts_the_reference_left() {
        let empty = Message::parse(b"r\n").unwrap();
        assert!(empty.reference_used_by().is_none());
        assert!(empty.canonical_wire().is_none());

        let zero = Message::parse(b"r 0\n").unwrap();
        assert!(zero.reference_used_by().is_none());
        assert!(zero.canonical_wire().is_none());
        assert_ne!(empty, zero);
        assert!(Message::try_from(empty).is_err());

        // The second position cannot stand in for the absent frequency.
        assert!(Message::from_fields(["B"]).is_err());
        assert!(Message::parse(b"r B\n").is_err());
        let extended = Message::parse(b"r 0 B vendor=1\n").unwrap();
        assert_eq!(extended.canonical_wire().as_deref(), Some("r 0 B\n"));
    }
}
