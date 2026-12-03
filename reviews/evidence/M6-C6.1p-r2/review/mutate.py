from pathlib import Path
import sys
mode=sys.argv[1]
p=Path('crates/model/src/document/index.rs' if mode=='delete' else 'crates/model/src/document/mod.rs')
s=p.read_text(encoding='utf-8')
if mode=='delete':
    s=s.replace('(true, None) => idx.remove_entry(key),','(true, None) => {},')
else:
    field='bank_users' if mode=='bank' else 'element_scene'
    s=s.replace(f'if self.{field} == prev.{field} {{','if true {')
p.write_text(s,encoding='utf-8',newline='\n')
