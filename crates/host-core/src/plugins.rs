//! V22 plugin registry. Original, zero dependencies.
//! Manifests are parsed and validated; enabling a plugin needs a
//! trusted workspace, and unknown capabilities are rejected.
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct Manifest{pub name:String,pub version:String,pub capabilities:Vec<String>}
const KNOWN:[&str;4]=["read","write","terminal","network"];
pub fn parse_manifest(text:&str)->Result<Manifest,String>{
 let mut name=String::new();let mut version=String::new();let mut caps=Vec::new();
 for line in text.lines(){let line=line.trim();
  if line.is_empty()||line.starts_with('#'){continue}
  let (k,v)=line.split_once('=').ok_or("bad manifest line")?;
  match k.trim(){"name"=>name=v.trim().into(),"version"=>version=v.trim().into(),
   "capabilities"=>caps=v.split(',').map(|c|c.trim().to_string()).filter(|c|!c.is_empty()).collect(),
   _=>return Err(format!("unknown manifest key: {}",k.trim()))}}
 if name.is_empty()||version.is_empty(){return Err("name and version required".into())}
 for c in &caps{if !KNOWN.contains(&c.as_str()){return Err(format!("unknown capability: {c}"))}}
 Ok(Manifest{name,version,capabilities:caps})}
#[derive(Debug,Default)]
pub struct Registry{enabled:Vec<Manifest>}
impl Registry{
 pub fn new()->Self{Self::default()}
 pub fn enable(&mut self,m:Manifest,trusted:bool)->Result<(),String>{
  if !trusted{return Err("workspace not trusted".into())}
  if self.enabled.iter().any(|e|e.name==m.name){return Err("already enabled".into())}
  self.enabled.push(m);Ok(())}
 pub fn disable(&mut self,name:&str)->bool{
  let before=self.enabled.len();self.enabled.retain(|e|e.name!=name);self.enabled.len()!=before}
 pub fn list(&self)->Vec<String>{self.enabled.iter().map(|e|format!("{} {}",e.name,e.version)).collect()}
}
#[cfg(test)]mod tests{use super::*;
 const M:&str="name = demo\nversion = 1.0\ncapabilities = read, write\n";
 #[test]fn parses(){let m=parse_manifest(M).unwrap();assert_eq!(m.name,"demo");assert_eq!(m.capabilities.len(),2);}
 #[test]fn unknown_capability_rejected(){assert!(parse_manifest("name=x\nversion=1\ncapabilities=fly\n").is_err());}
 #[test]fn missing_fields_rejected(){assert!(parse_manifest("name=x\n").is_err());}
 #[test]fn enable_needs_trust(){let mut r=Registry::new();
  assert!(r.enable(parse_manifest(M).unwrap(),false).is_err());
  assert!(r.enable(parse_manifest(M).unwrap(),true).is_ok());}
 #[test]fn duplicate_and_disable(){let mut r=Registry::new();
  r.enable(parse_manifest(M).unwrap(),true).unwrap();
  assert!(r.enable(parse_manifest(M).unwrap(),true).is_err());
  assert!(r.disable("demo"));assert!(r.list().is_empty());}
}
