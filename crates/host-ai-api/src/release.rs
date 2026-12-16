//! V23 release packager. Original, zero dependencies.
//! Builds honest release notes and a checklist; a release with a
//! failing check is reported not-ready instead of shipped blind.
#[derive(Debug,Clone,Copy,PartialEq,Eq,PartialOrd,Ord)]
pub struct Version(pub u32,pub u32,pub u32);
pub fn parse_version(s:&str)->Result<Version,String>{
 let parts:Vec<&str>=s.trim().trim_start_matches('v').split('.').collect();
 if parts.len()!=3{return Err("version must be x.y.z".into())}
 let n=|p:&str|p.parse::<u32>().map_err(|_|"bad version number".to_string());
 Ok(Version(n(parts[0])?,n(parts[1])?,n(parts[2])?))}
impl Version{pub fn bump_minor(&self)->Version{Version(self.0,self.1+1,0)}
 pub fn label(&self)->String{format!("{}.{}.{}",self.0,self.1,self.2)}}
#[derive(Debug,Default)]
pub struct Checklist{items:Vec<(String,bool)>}
impl Checklist{
 pub fn new()->Self{Self::default()}
 pub fn add(&mut self,name:&str,ok:bool){self.items.push((name.into(),ok))}
 pub fn ready(&self)->bool{!self.items.is_empty()&&self.items.iter().all(|(_,ok)|*ok)}
 pub fn failing(&self)->Vec<String>{self.items.iter().filter(|(_,ok)|!ok).map(|(n,_)|n.clone()).collect()}
}
pub fn release_notes(version:&Version,changes:&[&str])->String{
 let mut out=format!("## {} \n",version.label());
 for c in changes{out.push_str(&format!("- {c}\n"))}
 out}
#[cfg(test)]mod tests{use super::*;
 #[test]fn parses_and_bumps(){let v=parse_version("0.23.0").unwrap();
  assert_eq!(v.bump_minor().label(),"0.24.0");}
 #[test]fn bad_version_rejected(){assert!(parse_version("1.2").is_err());assert!(parse_version("a.b.c").is_err());}
 #[test]fn checklist_fail_closed(){let mut c=Checklist::new();assert!(!c.ready());
  c.add("tests",true);assert!(c.ready());c.add("docs",false);
  assert!(!c.ready());assert_eq!(c.failing(),vec!["docs".to_string()]);}
 #[test]fn notes_list_changes(){let n=release_notes(&Version(0,23,0),&["one","two"]);
  assert!(n.contains("0.23.0")&&n.contains("- one")&&n.contains("- two"));}
 #[test]fn version_ordering(){assert!(parse_version("0.23.0").unwrap()>parse_version("0.9.9").unwrap());}
}
