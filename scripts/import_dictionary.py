"""Import a local snapshot of jqtmviyu/flypy 10.9.c; no automatic updates."""
import argparse, pathlib, hashlib, json, re
p=argparse.ArgumentParser();p.add_argument('repo',type=pathlib.Path);p.add_argument('--out',type=pathlib.Path,default=pathlib.Path('data/flypy.tsv'));p.add_argument('--full-char',action='store_true');a=p.parse_args()
root=a.repo; header=(root/'flypy.dict.yaml').read_text(encoding='utf-8-sig');assert re.search(r'version:\s*[\"\']?10\.9\.c',header), 'Expected 10.9.c'
names=['fast.symbols','primary','secondary','symbols','secondary.short.code']+(['full.char'] if a.full_char else [])+['full']
seen=set();rows=[];hashes={}
for name in names:
 f=root/'flypy'/f'flypy.{name}.dict.yaml';raw=f.read_bytes();hashes[str(f.relative_to(root))]=hashlib.sha256(raw).hexdigest();body=False
 for line in raw.decode('utf-8-sig').splitlines():
  if not body:
   if line.strip()=='...':body=True
   continue
  if not line or line.startswith('#'):continue
  parts=line.split('\t');
  if len(parts)<2:continue
  text,code=parts[:2];code=code.strip()
  if not re.fullmatch('[a-z;]{1,4}',code):continue
  pair=(text,code)
  if pair not in seen:seen.add(pair);rows.append(pair)
 if not body:raise ValueError(f'No dictionary body: {f}')
if len(rows)<1000:raise ValueError('Unexpectedly small dictionary')
a.out.parent.mkdir(parents=True,exist_ok=True);a.out.write_text(''.join(f'{t}\t{c}\n' for t,c in rows),encoding='utf-8');a.out.with_suffix('.lock.json').write_text(json.dumps({'version':'10.9.c','files':hashes,'entries':len(rows),'full_char':a.full_char},indent=2),encoding='utf-8');print(len(rows),'entries')
