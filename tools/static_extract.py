#!/usr/bin/env python3
"""Read PyInstaller data and Python 3.11+ marshal structures; never execute code."""
import argparse, json, struct, zlib
from pathlib import Path
class Reader:
 def __init__(self,data): self.data=data; self.pos=0; self.refs=[]
 def take(self,n):
  if n<0 or self.pos+n>len(self.data): raise ValueError('invalid length')
  d=self.data[self.pos:self.pos+n]; self.pos+=n; return d
 def i(self): return struct.unpack('<i',self.take(4))[0]
 def obj(self):
  tag=self.take(1)[0]; flag=tag&128; tag=chr(tag&127); idx=None
  if flag: idx=len(self.refs); self.refs.append(None)
  if tag=='r': return self.refs[self.i()]
  if tag=='N': v=None
  elif tag=='F': v=False
  elif tag=='T': v=True
  elif tag=='i': v=self.i()
  elif tag=='l':
   n=self.i(); v=sum(struct.unpack('<H',self.take(2))[0]<<(15*i) for i in range(abs(n))); v=v if n>=0 else -v
  elif tag==':': v={'slice':[self.obj(),self.obj(),self.obj()]}
  elif tag=='g': v=struct.unpack('<d',self.take(8))[0]
  elif tag in ('s','t','u','a','A'): v=self.take(self.i()); v=v if tag=='s' else v.decode('utf8')
  elif tag in ('z','Z'): v=self.take(self.take(1)[0]).decode('utf8')
  elif tag in ('(',')','[','<','>'):
   n=self.take(1)[0] if tag==')' else self.i(); v=[self.obj() for _ in range(n)]
  elif tag=='c':
   v={'type':'code'}
   for k in ['argcount','posonlyargcount','kwonlyargcount','stacksize','flags']: v[k]=self.i()
   for k in ['code','consts','names','localsplusnames','localspluskinds','filename','name','qualname']: v[k]=self.obj()
   v['firstlineno']=self.i(); v['linetable']=self.obj(); v['exceptiontable']=self.obj()
  elif tag=='0': v=None
  else: raise ValueError(f'unknown tag {tag!r} at {self.pos-1}')
  if idx is not None: self.refs[idx]=v
  return v

def clean(v):
 if isinstance(v,bytes): return {'hex':v.hex()}
 if isinstance(v,list): return [clean(i) for i in v]
 if isinstance(v,dict): return {k:clean(i) for k,i in v.items()}
 return v

def main():
 ap=argparse.ArgumentParser(); ap.add_argument('exe',type=Path); ap.add_argument('--out',type=Path,default=Path('artifacts')); args=ap.parse_args()
 p=args.exe.read_bytes(); cookie=p.rfind(b'MEI\x0c\x0b\x0a\x0b\x0e')
 if cookie<0: raise ValueError('PyInstaller cookie missing')
 _,size,toc,tl,ver,lib=struct.unpack('!8sIIII64s',p[cookie:cookie+88]); start=cookie+88-size
 args.out.mkdir(exist_ok=True); entries=[]; pos=start+toc
 while pos<start+toc+tl:
  length,offset,compressed,size,flag,kind=struct.unpack('!IIIIBc',p[pos:pos+18]); name=p[pos+18:pos+length].split(b'\0')[0].decode(); pos+=length
  if length<18: raise ValueError('invalid archive entry')
  entries.append(dict(name=name,offset=start+offset,compressed=compressed,size=size,compression=flag,kind=kind.decode()))
  if kind in (b's',b'm',b'z') or name in ('gia_logo.png','gia_logo.ico'):
   data=p[start+offset:start+offset+compressed]; data=zlib.decompress(data) if flag else data
   if len(data)!=size: raise ValueError('archive size mismatch')
   path=args.out/(Path(name).name+('.marshal' if kind in (b's',b'm') else '')); path.write_bytes(data)
   if name=='MizuAuto':
    r=Reader(data); obj=r.obj(); assert r.pos==len(data); (args.out/'MizuAuto.code.json').write_text(json.dumps(clean(obj),ensure_ascii=False,indent=2))
 (args.out/'archive-index.json').write_text(json.dumps(dict(cookie_offset=cookie,archive_start=start,python_version=ver,library=lib.split(b'\0')[0].decode(),entries=entries),indent=2))
 print(f'Python {ver}, {len(entries)} entries, archive at {start}; data parsed, no code executed')
if __name__=='__main__': main()
