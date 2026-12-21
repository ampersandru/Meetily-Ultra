// Adapted from Zackriya-Solutions/meetily 41daaa5 (MIT).
const fs = require('node:fs');
const path = require('node:path');
const requiredOff = ['GGML_NATIVE','GGML_AVX512','GGML_AVX512_VBMI','GGML_AVX512_VNNI','GGML_AVX512_BF16'];
function unsafeFlags(text) {
  return /AdvancedVectorExtensions(?:512|10)|(?:\/|-)arch[:=](?:AVX512[^\s";]*|AVX10[^\s";]*)|\+avx512[a-z0-9]*|-m(?:avx512[^\s";]*|avxvnni[^\s";]*|amx[^\s";]*)|-m(?:arch|cpu)=(?!x86-64(?:-v[23])?(?:[\s";]|$))[^\s";]+/i.test(text);
}
function checkCache(cache) {
  const text = fs.readFileSync(cache,'utf8');
  const values = new Map(text.split(/\r?\n/).map(line=>/^([^#/:][^:]*):[^=]+=(.*)$/.exec(line)).filter(Boolean).map(m=>[m[1],m[2].trim()]));
  for(const flag of requiredOff)if(values.get(flag)!=='OFF')throw new Error(`${flag} must be explicitly OFF in ${cache}`);
  if(values.get('GGML_AVX2')!=='ON'||values.get('MEETILY_WINDOWS_CPU_BASELINE')!=='avx2-v1')throw new Error(`Missing Windows AVX2 policy receipt in ${cache}`);
  for(const [name,value]of values){
    if(/^GGML_(?:AVX512|AVX_VNNI|AVX_NE_CONVERT|AMX)/.test(name)&&!['OFF','FALSE','NO','0'].includes(value))throw new Error(`Unsupported CPU feature ${name} in ${cache}`);
    if(/^CMAKE_(?:C|CXX|CUDA)_FLAGS/.test(name)&&unsafeFlags(value))throw new Error(`Nonportable compiler flags ${name} in ${cache}`);
  }
  // MSVC FindSIMD can select /arch:AVX512 without changing the option cache.
  // Inspect generated commands as well, without reading object/model files.
  let files=0,dirs=0;
  function visit(dir){if(++dirs>4096)throw new Error(`Native metadata directory limit exceeded: ${dir}`);for(const e of fs.readdirSync(dir,{withFileTypes:true})){
    if(e.isSymbolicLink())continue;
    const file=path.join(dir,e.name);
    if(e.isDirectory()){visit(file);continue;}
    if(!/^(?:build\.ninja|rules\.ninja|flags\.make)$/.test(e.name)&&!e.name.endsWith('.vcxproj'))continue;
    if(++files>512||fs.statSync(file).size>32*1024*1024)throw new Error(`Native command metadata exceeds verification bounds: ${file}`);
    if(unsafeFlags(fs.readFileSync(file,'utf8')))throw new Error(`Nonportable generated compiler flags in ${file}`);
  }}
  visit(path.dirname(cache));
  return cache;
}
function cachesForProfile(profile){
  const dir=path.join(path.resolve(profile),'build');
  const caches=fs.existsSync(dir)?fs.readdirSync(dir,{withFileTypes:true}).filter(e=>e.isDirectory()&&e.name.startsWith('whisper-rs-sys-')).map(e=>path.join(dir,e.name,'out','build','CMakeCache.txt')).filter(p=>fs.existsSync(p)):[];
  return caches;
}
function verifyProfile(profile){
  const caches=cachesForProfile(profile);
  if(!caches.length)throw new Error(`No Whisper CMake cache in ${profile}; rebuild into a fresh CARGO_TARGET_DIR before packaging`);
  for(const cache of caches)checkCache(cache);
  return caches;
}
function profilesForTarget(target,profile){return [path.join(target,profile),path.join(target,'x86_64-pc-windows-msvc',profile)].filter(p=>cachesForProfile(p).length);}
function main(args){
  if(args.length>1)throw new Error('Usage: node verify-portable-ggml.cjs [target/profile directory]');
  if(!args.length&&process.platform!=='win32'){console.log('Windows Whisper portability gate: not a Windows bundle.');return;}
  const root=path.resolve(__dirname,'..');const target=path.resolve(process.env.CARGO_TARGET_DIR||path.join(root,'target'));
  const profile=process.env.TAURI_ENV_DEBUG==='true'?'debug':'release';
  const profiles=args.length?[args[0]]:profilesForTarget(target,profile);
  if(!profiles.length)throw new Error(`No Windows native build outputs under ${target}; a prebuilt installer without native build evidence cannot be qualified`);
  let count=0;for(const p of profiles)count+=verifyProfile(p).length;
  console.log(`Verified Windows Whisper AVX2 portability (${count} native cache(s)).`);
}
module.exports={unsafeFlags,checkCache,verifyProfile,profilesForTarget,main};
if(require.main===module){try{main(process.argv.slice(2));}catch(error){console.error(`${error.message}\nUse a fresh target directory; do not bundle cached host-native binaries.`);process.exitCode=1;}}
