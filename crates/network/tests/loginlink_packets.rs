use commons::crypt::{
    GS_STATIC_BLOWFISH_KEY, NewCrypt, RawRsaKeyPair, RsaPublicModulus, gs_decrypt, gs_encrypt,
};
use commons::network::PacketReader;
use loginserver::gs_link::packets as ls;
use network::loginlink::SessionKey;
use network::loginlink::packets as gs;

#[test]
fn ls_to_gs_packets_parse() {
    let pair = RawRsaKeyPair::generate(512);
    let modulus = pair.modulus_java_bytes();
    let init_bytes = ls::init_ls(0x0106, &modulus);
    let init = gs::InitLs::read(&init_bytes[1..]).unwrap();
    assert_eq!(init.revision, 0x0106);
    assert_eq!(init.rsa_key, modulus);

    let ar = gs::AuthResponse::read(&ls::auth_response(1, "Bartz")[1..]).unwrap();
    assert_eq!(ar.server_id, 1);
    assert_eq!(ar.server_name, "Bartz");

    let key = loginserver::session::SessionKey {
        login_ok1: 1,
        login_ok2: 2,
        play_ok1: 3,
        play_ok2: 4,
    };
    for authed in [true, false] {
        let body = ls::player_auth_response("acc", &key, authed);
        let response = gs::PlayerAuthResponse::read(&body[1..]).unwrap();
        assert_eq!(response.account, "acc");
        assert_eq!(response.authed, authed);
        assert_eq!(response.key, Some(SessionKey::new(1, 2, 3, 4)));
    }

    assert_eq!(
        gs::read_account(&ls::kick_player("bob")[1..]).unwrap(),
        "bob"
    );
    assert_eq!(
        gs::read_account(&ls::request_characters("bob")[1..]).unwrap(),
        "bob"
    );

    assert_eq!(
        gs::read_login_server_fail(&ls::login_server_fail(7)[1..]).unwrap(),
        7
    );
}

#[test]
fn an_answer_without_a_key_has_none() {
    let crypt = NewCrypt::new(GS_STATIC_BLOWFISH_KEY);
    for len in 1..=8 {
        let account = "a".repeat(len);
        let mut w = commons::network::PacketWriter::new();
        w.write_u8(0x03);
        w.write_string(&account);
        w.write_u8(1);
        let mut packet = gs_encrypt(&crypt, w.into_bytes());
        assert!(gs_decrypt(&crypt, &mut packet));
        let par = gs::PlayerAuthResponse::read(&packet[1..]).unwrap();
        assert_eq!(par.account, account);
        assert!(par.authed);
        assert_eq!(par.key, None);
    }
}

#[test]
fn blowfish_key_rsa_roundtrips_to_ls() {
    let pair = RawRsaKeyPair::generate(512);
    let modulus = RsaPublicModulus::from_java_bytes(&pair.modulus_java_bytes());
    let key = commons::util::generate_hex(40);

    let packet = gs::blowfish_key(&key, &modulus);
    let mut r = PacketReader::new(&packet);
    assert_eq!(r.read_u8().unwrap(), 0x00);
    let len = usize::try_from(r.read_i32().unwrap()).unwrap();
    let block = r.read_bytes(len).unwrap();

    let decrypted = pair.decrypt_raw(block);
    let first = decrypted
        .iter()
        .position(|&b| b != 0)
        .unwrap_or(decrypted.len());
    assert_eq!(&decrypted[first..], &key[..]);
}

#[test]
fn auth_request_layout() {
    let hexid = commons::util::generate_hex(16);
    let hosts = vec![("127.0.0.0/8".to_string(), "127.0.0.1".to_string())];
    let bytes = gs::auth_request(1, false, false, 7777, 2000, &hexid, &hosts);

    let mut r = PacketReader::new(&bytes);
    assert_eq!(r.read_u8().unwrap(), 0x01);
    assert_eq!(r.read_u8().unwrap(), 1);
    assert_eq!(r.read_u8().unwrap(), 0);
    assert_eq!(r.read_u8().unwrap(), 0);
    assert_eq!(r.read_i16().unwrap(), 7777);
    assert_eq!(r.read_i32().unwrap(), 2000);
    assert_eq!(usize::try_from(r.read_i32().unwrap()), Ok(hexid.len()));
    assert_eq!(r.read_bytes(hexid.len()).unwrap(), &hexid[..]);
    assert_eq!(r.read_i32().unwrap(), 1);
    assert_eq!(r.read_string().unwrap(), "127.0.0.0/8");
    assert_eq!(r.read_string().unwrap(), "127.0.0.1");
}

#[test]
fn player_auth_request_key_order() {
    let key = SessionKey::new(11, 12, 21, 22);
    let bytes = gs::player_auth_request("acc", &key);
    let mut r = PacketReader::new(&bytes);
    assert_eq!(r.read_u8().unwrap(), 0x05);
    assert_eq!(r.read_string().unwrap(), "acc");
    assert_eq!(r.read_i32().unwrap(), 21);
    assert_eq!(r.read_i32().unwrap(), 22);
    assert_eq!(r.read_i32().unwrap(), 11);
    assert_eq!(r.read_i32().unwrap(), 12);
}
