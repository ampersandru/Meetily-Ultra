const {test}=require('node:test');
const assert=require('node:assert/strict');
const fs=require('node:fs');const os=require('node:os');const path=require('node:path');const {spawnSync}=require('node:child_process');
const {verifyProfile,unsafeFlags,profilesForTarget}=require('../verify-portable-ggml.cjs');
const root=path.resolve(__dirname,'../..');
function temporary(t){const dir=fs.mkdtempSync(path.join(os.tmpdir(),'whisper portable '));t.after(()=>fs.rmSync(dir,{recursive:true,force:true}));return dir;}
function cache(t,overrides={},name='safe',profile){profile??=temporary(t);const dir=path.join(profile,'build',`whisper-rs-sys-${name}`,'out','build');fs.mkdirSync(dir,{recursive:true});const fields={GGML_NATIVE:'OFF',GGML_AVX2:'ON',GGML_AVX512:'OFF',GGML_AVX512_VBMI:'OFF',GGML_AVX512_VNNI:'OFF',GGML_AVX512_BF16:'OFF',MEETILY_WINDOWS_CPU_BASELINE:'avx2-v1',...overrides};fs.writeFileSync(path.join(dir,'CMakeCache.txt'),Object.entries(fields).filter(([,v])=>v!==null).map(([k,v])=>`${k}:${k.startsWith('GGML_')?'BOOL':'STRING'}=${v}`).join('\n').replaceAll('\\n','\n'));return {profile,dir};}
test('a host-native cache is rejected even when every AVX512 option says OFF',t=>{const {profile}=cache(t,{GGML_NATIVE:'ON'});assert.throws(()=>verifyProfile(profile),/GGML_NATIVE/);});
test('missing cache, missing flags, missing policy receipt and any unsafe sibling fail closed',t=>{
 assert.throws(()=>verifyProfile(temporary(t)),/No Whisper/);
 for(const overrides of [{GGML_AVX512:null},{GGML_AVX512_VNNI:'ON'},{MEETILY_WINDOWS_CPU_BASELINE:null}]){const {profile}=cache(t,overrides);assert.throws(()=>verifyProfile(profile));}
 const {profile}=cache(t);cache(t,{GGML_NATIVE:'ON'},'old',profile);assert.throws(()=>verifyProfile(profile),/GGML_NATIVE/);
});
test('AVX2 CPU and CUDA caches pass without changing GPU architectures',t=>{const {profile}=cache(t,{GGML_CUDA:'ON',CMAKE_CUDA_ARCHITECTURES:'75;80;86;89;120'});assert.equal(verifyProfile(profile).length,1);});
test('compiler environment and generated commands cannot inject advanced CPU instructions',t=>{
 for(const flag of ['/arch:AVX512','/ARCH:AVX512','-march=native','-march=znver5','-mavx512f','-mavxvnni','-mamx-tile','-Xclang +avx512f','<EnhancedInstructionSet>AdvancedVectorExtensions512</EnhancedInstructionSet>'])assert.equal(unsafeFlags(flag),true,flag);
 for(const flag of ['/arch:AVX2','-march=x86-64-v2','-march=x86-64-v3','-mavx2','--generate-code=arch=compute_120,code=sm_120'])assert.equal(unsafeFlags(flag),false,flag);
 const inherited=cache(t,{CMAKE_CXX_FLAGS_RELEASE:'/O2 /arch:AVX512'});assert.throws(()=>verifyProfile(inherited.profile),/compiler flags/);
 for(const file of ['build.ninja',path.join('ggml','ggml.vcxproj'),path.join('CMakeFiles','ggml.dir','flags.make')]){const {profile,dir}=cache(t);const output=path.join(dir,file);fs.mkdirSync(path.dirname(output),{recursive:true});fs.writeFileSync(output,'FLAGS = /O2 /arch:AVX512');assert.throws(()=>verifyProfile(profile),/generated compiler flags/);}
});
function configure(t,system){const dir=temporary(t),src=path.join(dir,'source'),build=path.join(dir,'build');fs.mkdirSync(src);fs.writeFileSync(path.join(src,'CMakeLists.txt'),'cmake_minimum_required(VERSION 3.20)\nproject(Portability NONE)\noption(GGML_AVX512 "hostile default" ON)\n'.replaceAll('\\n','\n'));
 const result=spawnSync('cmake',['-G','Ninja','-S',src,'-B',build,`-DCMAKE_SYSTEM_NAME=${system}`,'-DCMAKE_SYSTEM_PROCESSOR=AMD64',`-DCMAKE_PROJECT_INCLUDE=${path.join(root,'.github/force-portable-ggml.cmake').replaceAll('\\','/')}`,'-DGGML_NATIVE=ON','-DGGML_AVX512=ON','-DGGML_AVX512_VNNI=ON','-DGGML_CUDA=ON','-DCMAKE_CUDA_ARCHITECTURES=75;80;86;89;120'],{encoding:'utf8'});assert.equal(result.status,0,result.stdout+result.stderr);return fs.readFileSync(path.join(build,'CMakeCache.txt'),'utf8');}
test('real CMake hook overrides stale Windows options before nested ggml defaults',t=>{const text=configure(t,'Windows');for(const flag of ['GGML_NATIVE','GGML_AVX512','GGML_AVX512_VNNI'])assert.match(text,new RegExp(`^${flag}:BOOL=OFF$`,'m'));assert.match(text,/^GGML_AVX2:BOOL=ON$/m);assert.match(text,/^GGML_CUDA:UNINITIALIZED=ON$/m);assert.match(text,/^CMAKE_CUDA_ARCHITECTURES:UNINITIALIZED=75;80;86;89;120$/m);assert.match(text,/^MEETILY_WINDOWS_CPU_BASELINE:STRING=avx2-v1$/m);});
test('real CMake hook leaves non-Windows builds unchanged',t=>{const text=configure(t,'Linux');assert.match(text,/^GGML_NATIVE:UNINITIALIZED=ON$/m);assert.match(text,/^GGML_AVX512:BOOL=ON$/m);assert.doesNotMatch(text,/MEETILY_WINDOWS_CPU_BASELINE/);});
test('explicit CLI target/profile with spaces is supported and unsafe output returns nonzero',t=>{const {profile}=cache(t);const cli=path.join(root,'.github/verify-portable-ggml.cjs');assert.equal(spawnSync(process.execPath,[cli,profile]).status,0);cache(t,{GGML_NATIVE:'ON'},'unsafe',profile);assert.notEqual(spawnSync(process.execPath,[cli,profile]).status,0);});

test('default discovery ignores host build-script folders and finds explicit target output',t=>{const target=temporary(t);fs.mkdirSync(path.join(target,'release','build','whisper-rs-sys-host'),{recursive:true});const profile=path.join(target,'x86_64-pc-windows-msvc','release');cache(t,{},'safe',profile);assert.deepEqual(profilesForTarget(target,'release'),[profile]);});
