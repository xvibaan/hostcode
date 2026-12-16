//! V18 context packer. Original, zero dependencies.
//! Packs context items by priority under a hard budget so a model
//! call never silently overflows, and redacts secret-looking tokens.
#[derive(Debug,Clone)]
pub struct Item{pub name:String,pub text:String,pub priority:u8}
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct Packed{pub text:String,pub included:Vec<String>,pub dropped:Vec<String>}
pub fn pack(items:&[Item],budget_chars:usize)->Packed{
 let mut sorted:Vec<&Item>=items.iter().collect();
 sorted.sort_by(|a,b|b.priority.cmp(&a.priority).then(a.name.cmp(&b.name)));
 let mut out=String::new();let mut included=Vec::new();let mut dropped=Vec::new();
 for it in sorted{
  let chunk=format!("## {}\n{}\n",it.name,crate::redact(&it.text));
  if out.chars().count()+chunk.chars().count()<=budget_chars{
   out.push_str(&chunk);included.push(it.name.clone());}
  else{dropped.push(it.name.clone());}}
 Packed{text:out,included,dropped}}
#[cfg(test)]mod tests{use super::*;
 fn item(n:&str,t:&str,p:u8)->Item{Item{name:n.into(),text:t.into(),priority:p}}
 #[test]fn priority_wins_budget(){let p=pack(&[item("low","aaaa",1),item("high","bbbb",9)],20);
  assert_eq!(p.included,vec!["high".to_string()]);assert_eq!(p.dropped,vec!["low".to_string()]);}
 #[test]fn budget_never_exceeded(){let p=pack(&[item("a",&"word ".repeat(200),5)],100);
  assert!(p.text.chars().count()<=100);assert_eq!(p.dropped.len(),1);}
 #[test]fn secret_redacted(){let p=pack(&[item("a","key abcdefghijklmnopqrstuvwx ok",5)],500);
  assert!(!p.text.contains("abcdefghijklmnopqrstuvwx"));}
 #[test]fn empty_pack(){let p=pack(&[],100);assert!(p.text.is_empty()&&p.included.is_empty());}
 #[test]fn all_fit(){let p=pack(&[item("a","one",1),item("b","two",2)],500);
  assert_eq!(p.included.len(),2);assert!(p.dropped.is_empty());}
}
