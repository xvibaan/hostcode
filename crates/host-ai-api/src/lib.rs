//! HostCode V8 API-first foundation. Original, zero dependencies.
//! Cloud/API models primary; local model optional, sized to system.

pub mod agent;
pub mod ndjson;
pub mod provider;
pub mod runtime;
pub mod slot;
pub mod manager;
pub mod verify;
pub mod context;
pub mod board;
pub mod gate;
pub mod memory;
pub mod release;
pub mod doctor;
pub mod control;
pub mod dashboard;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiError { Cancelled, TrustDenied, Provider(String), Invalid(String) }
impl std::fmt::Display for AiError {
    fn fmt(&self, f:&mut std::fmt::Formatter<'_>)->std::fmt::Result{
        match self { Self::Cancelled=>write!(f,"cancelled"), Self::TrustDenied=>write!(f,"trust denied"),
        Self::Provider(m)|Self::Invalid(m)=>write!(f,"{m}") }
    }
}
impl std::error::Error for AiError {}

/// Secret that never prints its value.
pub struct SecretString(String);
impl SecretString {
    pub fn new(v: impl Into<String>) -> Self { Self(v.into()) }
    pub fn expose(&self) -> &str { &self.0 }
    pub fn is_empty(&self) -> bool { self.0.is_empty() }
}
impl std::fmt::Debug for SecretString { fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result{ write!(f,"SecretString(***)") } }
/// Reject secrets in config files: env only.
pub fn secret_from_env(key:&str)->Option<SecretString>{ std::env::var(key).ok().filter(|v|!v.is_empty()).map(SecretString::new) }
pub fn config_contains_secret(text:&str)->bool{
    let t=text.to_ascii_lowercase();
    ["api_key","apikey","secret","password","token =","token="].iter().any(|k|t.contains(k))
}

#[derive(Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);
impl CancelToken {
    pub fn new()->Self{Self::default()}
    pub fn cancel(&self){self.0.store(true,Ordering::SeqCst)}
    pub fn is_cancelled(&self)->bool{self.0.load(Ordering::SeqCst)}
    pub fn check(&self)->Result<(),AiError>{ if self.is_cancelled(){Err(AiError::Cancelled)}else{Ok(())} }
}

#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum Capability { Read, Write, Terminal, Network }
#[derive(Debug,Clone,Copy,Default)]
pub struct TrustGate { pub read:bool, pub write:bool, pub terminal:bool, pub network:bool }
impl TrustGate {
    pub fn read_only()->Self{Self{read:true,..Default::default()}}
    pub fn allow(&self,c:Capability)->bool{ match c{Capability::Read=>self.read,Capability::Write=>self.write,Capability::Terminal=>self.terminal,Capability::Network=>self.network} }
    pub fn check(&self,c:Capability)->Result<(),AiError>{ if self.allow(c){Ok(())}else{Err(AiError::TrustDenied)} }
}

#[derive(Debug,Clone,PartialEq,Eq)]
pub enum StreamEvent { Text(String), ToolCall{name:String,args:String}, Done, Error(String) }

#[derive(Debug,Clone)]
pub struct ChatRequest { pub model:String, pub prompt:String, pub max_tokens:u32 }
pub trait AiProvider {
    fn name(&self)->&str;
    fn chat(&self, req:&ChatRequest, cancel:&CancelToken, sink:&mut dyn FnMut(StreamEvent))->Result<(),AiError>;
}
pub trait ToolHandler {
    fn name(&self)->&str;
    fn capability(&self)->Capability;
    fn run(&self, args:&str, gate:&TrustGate)->Result<String,AiError>;
}

/// Local model sizing: never overload the laptop.
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum LocalTier { ApiOnly, Small, Medium, Large }
pub fn local_tier(ram_gib:u32)->LocalTier{
    match ram_gib { 0..=7=>LocalTier::ApiOnly, 8..=15=>LocalTier::Small, 16..=31=>LocalTier::Medium, _=>LocalTier::Large }
}
pub fn tier_spec(t:LocalTier)->(&'static str,u32){
    match t { LocalTier::ApiOnly=>("api-only",0), LocalTier::Small=>("1.5B-3B Q4_K_M",2048),
    LocalTier::Medium=>("7B Q4_K_M",4096), LocalTier::Large=>("7B-14B Q4_K_M",8192) }
}
pub fn thread_cap(cores:usize)->usize{ (cores/2).max(1) }

/// Redact obvious secrets from outbound context.
pub fn redact(text:&str)->String{
    text.split_whitespace().map(|w|{
        if w.len()>=20 && w.chars().all(|c|c.is_ascii_alphanumeric()||c=='-'||c=='_') { "***" } else { w }
    }).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Echo;
    impl AiProvider for Echo {
        fn name(&self)->&str{"echo"}
        fn chat(&self,req:&ChatRequest,c:&CancelToken,s:&mut dyn FnMut(StreamEvent))->Result<(),AiError>{
            c.check()?; s(StreamEvent::Text(req.prompt.clone())); s(StreamEvent::Done); Ok(())
        }
    }
    #[test] fn echo_streams(){ let mut v=vec![]; Echo.chat(&ChatRequest{model:"m".into(),prompt:"hi".into(),max_tokens:8},&CancelToken::new(),&mut|e|v.push(e)).unwrap(); assert_eq!(v.len(),2); }
    #[test] fn cancel_blocks(){ let c=CancelToken::new(); c.cancel(); assert!(Echo.chat(&ChatRequest{model:"m".into(),prompt:"hi".into(),max_tokens:8},&c,&mut|_|{}).is_err()); }
    #[test] fn secret_hidden(){ assert!(!format!("{:?}",SecretString::new("abc123")).contains("abc123")); }
    #[test] fn config_secret_rejected(){ assert!(config_contains_secret("api_key = x")); assert!(!config_contains_secret("model = x")); }
    #[test] fn trust_fail_closed(){ let g=TrustGate::read_only(); assert!(g.check(Capability::Read).is_ok()); assert!(g.check(Capability::Write).is_err()); assert!(g.check(Capability::Network).is_err()); }
    #[test] fn tiers(){ assert_eq!(local_tier(4),LocalTier::ApiOnly); assert_eq!(local_tier(8),LocalTier::Small); assert_eq!(local_tier(16),LocalTier::Medium); assert_eq!(local_tier(32),LocalTier::Large); }
    #[test] fn threads_capped(){ assert_eq!(thread_cap(8),4); assert_eq!(thread_cap(1),1); }
    #[test] fn redact_long(){ assert!(!redact("key abcdefghijklmnopqrstuvwx end").contains("abcdefghijklmnopqrstuvwx")); }
}
