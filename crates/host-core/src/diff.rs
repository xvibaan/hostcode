//! V17 staged diff review. Original, zero dependencies.
//! Parses a unified diff into files/hunks so a human (or gate) can
//! approve exactly what will change. Malformed input is rejected.
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct FileDiff{pub path:String,pub added:usize,pub removed:usize,pub hunks:usize}
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct DiffSummary{pub files:Vec<FileDiff>}
impl DiffSummary{
 pub fn total_added(&self)->usize{self.files.iter().map(|f|f.added).sum()}
 pub fn total_removed(&self)->usize{self.files.iter().map(|f|f.removed).sum()}
 pub fn is_empty(&self)->bool{self.files.is_empty()}
}
pub fn parse_diff(text:&str,max_lines:usize)->Result<DiffSummary,String>{
 let mut files:Vec<FileDiff>=Vec::new();let mut lines=0usize;
 for line in text.lines(){lines+=1;
  if lines>max_lines{return Err("diff too large".into())}
  if let Some(rest)=line.strip_prefix("+++ "){
   let path=rest.trim().trim_start_matches("b/").to_string();
   if path.is_empty()||path.contains(".."){return Err("bad diff path".into())}
   files.push(FileDiff{path,added:0,removed:0,hunks:0});}
  else if line.starts_with("@@"){
   match files.last_mut(){Some(f)=>f.hunks+=1,None=>return Err("hunk before file".into())}}
  else if line.starts_with('+')&&!line.starts_with("+++"){
   if let Some(f)=files.last_mut(){f.added+=1}}
  else if line.starts_with('-')&&!line.starts_with("---"){
   if let Some(f)=files.last_mut(){f.removed+=1}}}
 if files.iter().any(|f|f.hunks==0){return Err("file without hunks".into())}
 Ok(DiffSummary{files})}
#[cfg(test)]mod tests{use super::*;
 const D:&str="--- a/x.rs\n+++ b/x.rs\n@@ -1,2 +1,2 @@\n-old\n+new\n same\n";
 #[test]fn parses_counts(){let d=parse_diff(D,100).unwrap();
  assert_eq!(d.files[0].path,"x.rs");assert_eq!(d.total_added(),1);assert_eq!(d.total_removed(),1);}
 #[test]fn empty_diff_ok(){assert!(parse_diff("",10).unwrap().is_empty());}
 #[test]fn hunk_before_file_rejected(){assert!(parse_diff("@@ -1 +1 @@\n+x\n",10).is_err());}
 #[test]fn escape_path_rejected(){assert!(parse_diff("+++ b/../evil\n@@ -1 +1 @@\n+x\n",10).is_err());}
 #[test]fn oversized_rejected(){assert!(parse_diff(D,2).is_err());}
 #[test]fn file_without_hunk_rejected(){assert!(parse_diff("+++ b/x.rs\n",10).is_err());}
}
