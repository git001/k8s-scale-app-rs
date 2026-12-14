use super::*;

fn make_pem(tag: &str, content: Vec<u8>) -> String {
    pem::encode(&pem::Pem::new(tag, content))
}

fn config_with_certs(root_cert: Option<Vec<Vec<u8>>>) -> Config {
    let mut config = Config::new("http://127.0.0.1:1".parse().unwrap());
    config.root_cert = root_cert;
    config
}

#[test]
fn merge_extra_certs_keeps_the_existing_ca() {
    let mut config = config_with_certs(Some(vec![vec![1]]));
    merge_extra_certs(&mut config, vec![vec![2], vec![3]]);
    assert_eq!(config.root_cert, Some(vec![vec![1], vec![2], vec![3]]));
}

#[test]
fn merge_extra_certs_without_an_existing_ca() {
    let mut config = config_with_certs(None);
    merge_extra_certs(&mut config, vec![vec![2]]);
    assert_eq!(config.root_cert, Some(vec![vec![2]]));
}

#[test]
fn parse_pem_certificates_single_block() {
    let text = make_pem("CERTIFICATE", vec![1, 2, 3, 4]);
    let parsed = parse_pem_certificates(text.as_bytes()).unwrap();
    assert_eq!(parsed, vec![vec![1, 2, 3, 4]]);
}

#[test]
fn parse_pem_certificates_multiple_chain() {
    let mut text = make_pem("CERTIFICATE", vec![1; 4]);
    text.push_str(&make_pem("CERTIFICATE", vec![2; 4]));
    text.push_str(&make_pem("CERTIFICATE", vec![3; 4]));
    let parsed = parse_pem_certificates(text.as_bytes()).unwrap();
    assert_eq!(parsed, vec![vec![1; 4], vec![2; 4], vec![3; 4]]);
}

#[test]
fn parse_pem_certificates_filters_non_certificate_blocks() {
    let mut text = make_pem("CERTIFICATE", vec![7; 4]);
    text.push_str(&make_pem("PRIVATE KEY", vec![9; 4]));
    text.push_str(&make_pem("PUBLIC KEY", vec![11; 4]));
    text.push_str(&make_pem("CERTIFICATE", vec![13; 4]));
    let parsed = parse_pem_certificates(text.as_bytes()).unwrap();
    assert_eq!(parsed, vec![vec![7; 4], vec![13; 4]]);
}

#[test]
fn parse_pem_certificates_empty_input() {
    let parsed = parse_pem_certificates(b"").unwrap();
    assert!(parsed.is_empty());
}

#[test]
fn parse_pem_certificates_rejects_malformed_input() {
    let bad = b"-----BEGIN CERTIFICATE-----\nnot base64 !@#\n-----END CERTIFICATE-----\n";
    assert!(parse_pem_certificates(bad).is_err());
}
