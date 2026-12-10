#!/usr/bin/env python3
"""Opt-in helper integration gates. Supply public 16k mono PCM16 speech (<=11.6s).
Exercises real ASR, encoder-only alignment, bounded batching and a 30-35s window.
No model download or installer build; transcript output is not written.
"""
import argparse,json,pathlib,struct,subprocess,wave
p=argparse.ArgumentParser()
p.add_argument('--helper',required=True);p.add_argument('--model',required=True)
p.add_argument('--wav',required=True);p.add_argument('--backend',default='')
a=p.parse_args()
with wave.open(a.wav,'rb') as w:
 assert (w.getframerate(),w.getnchannels(),w.getsampwidth())==(16000,1,2)
 n=w.getnframes(); assert 10*16000<n<=35*16000//3
 raw=w.readframes(n); samples=struct.unpack('<'+'h'*n,raw)
 pcm=struct.pack('<'+'f'*n,*[v/32768 for v in samples])
# communicate() supplies a wall-clock timeout and drains stdout while writing
# the multi-MiB binary request, avoiding a bidirectional pipe deadlock.
def run(payload):
 proc=subprocess.run([a.helper,str(pathlib.Path(a.model).resolve())],input=payload,stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=360,check=True)
 rows=[json.loads(x) for x in proc.stdout.splitlines()]
 assert rows[0].get('ready')==1 and rows[0].get('experiments')==1
 return rows[1:]
def check(row,count):
 assert 'error' not in row and row.get('text','').strip() and row.get('words'),row
 if a.backend: assert row['backend'].lower().startswith(a.backend.lower()),row['backend']
 assert all(0<=w['start']<=w['end']<=count/16+100 for w in row['words'])
 assert all(x['start']<=y['start'] for x,y in zip(row['words'],row['words'][1:]))
first=run(f'en 1 {n}\n'.encode()+pcm)[0];check(first,n)
text=('  '+first['text'].strip()+'  ').encode()
payload=f'align en {n} {len(text)}\n'.encode()+text+pcm
payload+=b'batch en 1 2\n'+f'{n}\n'.encode()+pcm+f'{n}\n'.encode()+pcm
payload+=f'en 1 {3*n}\n'.encode()+pcm*3
payload+=f'en 1 {n}\n'.encode()+pcm
rows=run(payload);assert len(rows)==4
check(rows[0],n);assert rows[0]['text'].encode()==text,'Supplied text was rewritten'
assert len(rows[1]['results'])==2
for row in rows[1]['results']:check(row,n)
check(rows[2],3*n);check(rows[3],n)
assert rows[3]['text']==first['text'],'Session reuse changed ASR after alignment/batch'
print('PASS:',pathlib.Path(a.model).name,'encoder-only alignment preserves text; batch=2; 30-35s context; persistent protocol reuse; backend',first['backend'])
