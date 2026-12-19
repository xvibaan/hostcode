//! V21 session memory. Original, zero dependencies.
//! Notes are kept organised and searchable; anything that looks
//! like a secret is refused instead of stored.
#[derive(Debug,Clone)]
pub struct Note{pub topic:String,pub text:String}
#[derive(Debug,Default)]
pub struct Memory{notes:Vec<Note>}
impl Memory{
 pub fn new()->Self{Self::default()}
 pub fn notes(&self)->&[Note]{&self.notes}
 pub fn add(&mut self,topic:&str,text:&str)->Result<(),String>{
  if crate::config_contains_secret(text)||crate::config_contains_secret(topic){
   return Err("secret-looking note refused".into())}
  if topic.trim().is_empty()||text.trim().is_empty(){return Err("empty note".into())}
  self.notes.push(Note{topic:topic.into(),text:text.into()});Ok(())}
 pub fn search(&self,query:&str)->Vec<&Note>{
  let q=query.to_ascii_lowercase();
  self.notes.iter().filter(|n|n.topic.to_ascii_lowercase().contains(&q)
   ||n.text.to_ascii_lowercase().contains(&q)).collect()}
 pub fn topics(&self)->Vec<String>{
  let mut t:Vec<String>=self.notes.iter().map(|n|n.topic.clone()).collect();
  t.sort();t.dedup();t}
 pub fn len(&self)->usize{self.notes.len()}
 pub fn is_empty(&self)->bool{self.notes.is_empty()}
}
#[cfg(test)]mod tests{use super::*;
 #[test]fn add_and_search(){let mut m=Memory::new();m.add("gate","hold payment").unwrap();
  assert_eq!(m.search("PAYMENT").len(),1);assert_eq!(m.len(),1);}
 #[test]fn secret_refused(){let mut m=Memory::new();
  assert!(m.add("x","api_key = abc").is_err());assert!(m.is_empty());}
 #[test]fn empty_refused(){let mut m=Memory::new();assert!(m.add("","text").is_err());}
 #[test]fn topics_deduped(){let mut m=Memory::new();m.add("b","1").unwrap();m.add("a","2").unwrap();m.add("b","3").unwrap();
  assert_eq!(m.topics(),vec!["a".to_string(),"b".to_string()]);}
 #[test]fn no_match_empty(){let mut m=Memory::new();m.add("a","hello").unwrap();
  assert!(m.search("zzz").is_empty());}
}
