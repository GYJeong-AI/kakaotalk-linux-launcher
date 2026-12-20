"""Produce a separate test fixture from Unicode's versioned variation data."""
from collections import defaultdict
from pathlib import Path
import hashlib
import json
import sys

SHA256="ff1707564aa1f1b2fcf4ec92d609d4cb26940bc0d4dcf07f5328ad6879e84da3"
def pairs(raw):
    if hashlib.sha256(raw).hexdigest()!=SHA256:
        raise ValueError("expected the Unicode 18 emoji variation sequence file")
    result=defaultdict(dict)
    for line in raw.decode('utf-8').splitlines():
        line=line.split('#',1)[0].strip()
        if not line:continue
        sequence,style=[s.strip() for s in line.split(';')[:2]]
        base,vs=(chr(int(s,16)) for s in sequence.split())
        tag={'emoji style':'emoji','text style':'text'}[style]
        if vs!=dict(text='\ufe0e',emoji='\ufe0f')[tag] or tag in result[base]:
            raise ValueError('unexpected selector')
        result[base][tag]=base+vs
    if len(result)!=371 or not all(len(v)==2 for v in result.values()):
        raise ValueError('missing variation')
    return result

if __name__=="__main__":
    source,target=map(Path,sys.argv[1:])
    rows=pairs(source.read_bytes())
    expected=json.dumps(rows,ensure_ascii=False,indent=2).encode("utf-8")
    if target.is_symlink():
        raise ValueError("unexpected symlink")
    if target.exists():
        if target.read_bytes()!=expected:
            raise ValueError("different variation data already present")
    else:
        with target.open("xb") as f:
            f.write(expected)
    print(len(rows),'pairs')
