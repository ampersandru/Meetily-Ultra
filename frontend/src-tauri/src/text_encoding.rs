//! Deterministic text decoding: BOM Unicode, strict UTF-8, then Windows-1252.
//! Never use lossy UTF-8 for legacy documents: it silently destroys names/search terms.
pub fn decode(bytes: &[u8]) -> Result<String, String> {
    let marked_utf8=bytes.starts_with(&[0xef,0xbb,0xbf]);
    let text = if bytes.starts_with(&[0xff,0xfe]) || bytes.starts_with(&[0xfe,0xff]) {
        if bytes.len()%2 != 0 { return Err("Truncated UTF-16 text".into()); }
        let little=bytes[0]==0xff;
        let words=bytes[2..].chunks_exact(2).map(|b|if little {u16::from_le_bytes([b[0],b[1]])}else{u16::from_be_bytes([b[0],b[1]])}).collect::<Vec<_>>();
        String::from_utf16(&words).map_err(|_|"Invalid UTF-16 text")?
    } else {
        let bytes=bytes.strip_prefix(&[0xef,0xbb,0xbf]).unwrap_or(bytes);
        if let Ok(text)=std::str::from_utf8(bytes) { text.to_owned() } else {
            if marked_utf8{return Err("Invalid BOM-marked UTF-8 text".into())}
            const C1:[char;32]=['€','\u{81}','‚','ƒ','„','…','†','‡','ˆ','‰','Š','‹','Œ','\u{8d}','Ž','\u{8f}','\u{90}','‘','’','“','”','•','–','—','˜','™','š','›','œ','\u{9d}','ž','Ÿ'];
            bytes.iter().map(|&b|if (0x80..=0x9f).contains(&b){C1[(b-0x80)as usize]}else{char::from(b)}).collect()
        }
    };
    if text.chars().any(|c|c.is_control()&&!['\t','\n','\r','\u{c}'].contains(&c)) {return Err("Binary or unsupported text encoding; export as UTF-8 or BOM UTF-16".into());}
    Ok(text)
}
#[cfg(test)] mod tests {
 use super::*;
 #[test] fn legacy_unicode_and_binary(){
  assert_eq!(decode(b"caf\xe9,\x93hello\x94").unwrap(),"café,“hello”");
  assert_eq!(decode(&[0xff,0xfe,b'A',0,0xac,0x20]).unwrap(),"A€");
  assert_eq!(decode(&[0xfe,0xff,0,65]).unwrap(),"A");
  assert!(decode(&[0xef,0xbb,0xbf,0xff]).is_err());assert!(decode(&[0xef,0xbb,0xbf,0]).is_err());
  assert!(decode(&[0xff,0xfe,65]).is_err()); assert!(decode(b"abc\0def").is_err());
  assert_eq!(decode("日本語".as_bytes()).unwrap(),"日本語");
 }
}
