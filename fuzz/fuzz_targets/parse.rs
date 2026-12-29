#![no_main]
#[path = "../../src/lib.rs"]
mod rustmido;
libfuzzer_sys::fuzz_target!(|input: &[u8]| {
    if let Ok(f) = rustmido::parse(input.to_vec()) {
        let b = f.bytes().unwrap();
        assert_eq!(rustmido::parse(b.clone()).unwrap().bytes().unwrap(), b);
    }
});
