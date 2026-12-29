use std::{
    collections::{BTreeMap, HashMap},
    fs, io,
    path::Path,
    sync::OnceLock,
};

#[cfg(windows)]
mod tsf;
#[derive(Clone,Debug)] pub struct Rules { pub page_size:usize,pub auto_four:bool,pub completion:bool }
impl Default for Rules { fn default()->Self {Self{page_size:5,auto_four:true,completion:true}} }
#[derive(Clone,Debug,PartialEq,Eq)] pub struct Hint {pub text:String,pub red:bool}
#[derive(Clone, Debug)]
pub struct Candidate {
    pub text: String,
    pub hint: Option<Hint>,
    pub shape_hint: Option<&'static str>,
}

fn single_char_shape_hint(text: &str) -> Option<&'static str> {
    static HINTS: OnceLock<HashMap<char, &'static str>> = OnceLock::new();
    let mut chars = text.chars();
    let character = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    HINTS.get_or_init(|| {
        include_str!("../data/shape_hints.tsv")
            .lines()
            .filter_map(|line| {
                let (character, hint) = line.split_once('\t')?;
                Some((character.chars().next()?, hint))
            })
            .collect()
    }).get(&character).copied()
}
pub struct Dictionary {table:BTreeMap<String,Vec<String>>, optimal:HashMap<String,Vec<String>>,pub rules:Rules}
impl Dictionary {
 pub fn from_tsv(s:&str,rules:Rules)->Self {
 assert!((1..=9).contains(&rules.page_size)); let mut table:BTreeMap<String,Vec<String>>=BTreeMap::new();
 for line in s.lines(){let line=line.trim_start_matches('\u{feff}'); if line.starts_with('#'){continue} let mut fields=line.split('\t'); if let (Some(text),Some(code))=(fields.next(),fields.next()) {let code=code.trim(); if !text.is_empty() && !code.is_empty() && code.len()<=4 && code.bytes().all(|b| b.is_ascii_lowercase() || b==b';') {let v=table.entry(code.into()).or_default(); if !v.iter().any(|x|x==text){v.push(text.into());}}}}
 let mut d=Self{table,optimal:HashMap::new(),rules}; d.index();d
 }
 pub fn load(path:&Path,rules:Rules)->io::Result<Self>{Ok(Self::from_tsv(&fs::read_to_string(path)?,rules))}
 pub fn count(&self)->usize{self.table.values().map(Vec::len).sum()}
 fn auto(&self,code:&str,rows:&[String])->bool{self.rules.auto_four && (code.len()==4 || (code.len()==2 && code.starts_with(';'))) && rows.len()==1 && self.table.get(code).is_some_and(|v|v.len()==1)}
    pub fn menu(&self, code: &str) -> Vec<String> {
        if code.is_empty() {
            return vec![];
        }
        let mut out = self.table.get(code).cloned().unwrap_or_default();
        if code.len() == 1 {
            // Single-letter input only exposes the primary (Space) and secondary (;) options.
            out.truncate(2);
            return out;
        }
        if self.rules.completion {
            let single_char_only = code.len() == 2;
            for (k, v) in self.table.range(code.to_string()..) {
                if !k.starts_with(code) {
                    break;
                }
                if k == code {
                    continue;
                }
                for x in v {
                    if single_char_only && x.chars().count() != 1 {
                        continue;
                    }
                    if !out.contains(x) {
                        out.push(x.clone());
                    }
                }
            }
        }
        out
    }
 fn index(&mut self){let mut best:HashMap<String,Vec<String>>=HashMap::new();for code in self.table.keys(){let rows=self.menu(code); let auto=self.auto(code,&rows); for (i,text) in rows.iter().enumerate(){if !self.table[code].contains(text){continue} if auto && i!=0{continue} let page=i/self.rules.page_size; let pos=i%self.rules.page_size; let key=match pos{0=>"$".to_owned(),1=>";".to_owned(),n=>(n+1).to_string()}; let path=if auto{code.clone()}else{format!("{}{}{}",code,"]".repeat(page),key)}; let paths=best.entry(text.clone()).or_default(); if paths.first().map_or(true,|p|path.len()<p.len()){paths.clear();paths.push(path)}else if paths[0].len()==path.len() && !paths.contains(&path){paths.push(path)}}} for paths in best.values_mut(){paths.sort_by_key(|p| (p.contains(']'),p.ends_with('$'),p.len(),p.clone()));}self.optimal=best;}
 pub fn hint(&self,text:&str,typed:&str)->Option<Hint>{let paths=self.optimal.get(text)?; if let Some(rest)=paths.iter().find_map(|p|p.strip_prefix(typed)){Some(Hint{text:rest.into(),red:false})}else{Some(Hint{text:paths[0].clone(),red:true})}}
 pub fn paths(&self,text:&str)->Option<&[String]>{self.optimal.get(text).map(Vec::as_slice)}
}
#[derive(Default)]
pub struct Session {
    pub code: String,
    pub page: usize,
    pub english: bool,
    pub output: String,
    pub single_quote_open: bool,
    pub double_quote_open: bool,
}

impl Session{
 fn push_chinese_punctuation(&mut self, key: char) {
     let punctuation = match key {
         ',' => "，",
         '.' => "。",
         '!' => "！",
         '?' => "？",
         ':' => "：",
         ';' => "；",
         '\\' => "、",
         '(' => "（",
         ')' => "）",
         '[' => "【",
         ']' => "】",
         '{' => "『",
         '}' => "』",
         '<' => "《",
         '>' => "》",
         '$' => "￥",
         '^' => "……",
         '_' => "——",
         '\'' => {
             self.single_quote_open = !self.single_quote_open;
             if self.single_quote_open { "‘" } else { "’" }
         }
         '"' => {
             self.double_quote_open = !self.double_quote_open;
             if self.double_quote_open { "“" } else { "”" }
         }
         other => {
             self.output.push(other);
             return;
         }
     };
     self.output.push_str(punctuation);
 }

 pub fn page_count(&self, d: &Dictionary) -> usize {
     d.menu(&self.code).len().div_ceil(d.rules.page_size)
 }

 pub fn turn_page(&mut self, d: &Dictionary, forward: bool) -> bool {
     let next = if forward {
         self.page.checked_add(1).filter(|&page| page < self.page_count(d))
     } else {
         self.page.checked_sub(1)
     };
     if let Some(page) = next {
         self.page = page;
     }
     next.is_some()
 }

 pub fn candidates(&self, d: &Dictionary) -> Vec<Candidate> {
     d.menu(&self.code).into_iter()
         .skip(self.page * d.rules.page_size)
         .take(d.rules.page_size)
         .map(|text| Candidate {
             hint: d.hint(&text, &self.code),
             shape_hint: single_char_shape_hint(&text),
             text,
         })
         .collect()
 }
 pub fn select(&mut self,d:&Dictionary,n:usize)->bool{if let Some(t)=self.candidates(d).get(n){self.output.push_str(&t.text);self.clear();true}else{false}}
 pub fn clear(&mut self){self.code.clear();self.page=0;}
 pub fn toggle(&mut self){if !self.code.is_empty(){self.output.push_str(&self.code.clone());}self.clear();self.english=!self.english;}
 pub fn key(&mut self, d: &Dictionary, k: char) {
     if self.english {
         self.output.push(k);
         return;
     }
     match k {
         '\u{1b}' => self.clear(),
         '\u{8}' => {
             self.code.pop();
             self.page = 0;
         }
         ' ' => {
             if self.code.is_empty() {
                 self.output.push(' ');
             } else {
                 self.select(d, 0);
             }
         }
         '1'..='9' if !self.code.is_empty() => {
             self.select(d, k as usize - '1' as usize);
         }
         ';' if !self.candidates(d).is_empty() => {
             self.select(d, 1);
         }
         ']' if !self.code.is_empty() => { self.turn_page(d, true); }
         '[' if !self.code.is_empty() => { self.turn_page(d, false); }
         'a'..='z' | ';' => {
             if self.code.len() >= 4 && !self.select(d, 0) {
                 self.clear();
             }
             self.code.push(k);
             self.page = 0;
             if d.auto(&self.code, &d.menu(&self.code)) {
                 self.select(d, 0);
             }
         }
         _ => {
             if !self.code.is_empty() {
                 self.select(d, 0);
                 self.clear();
             }
             self.push_chinese_punctuation(k);
         }
     }
 }
}
