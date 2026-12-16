import {spawnSync} from 'node:child_process';
import {cpSync,existsSync,lstatSync,realpathSync,rmSync} from 'node:fs';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
const frontend=path.resolve(path.dirname(fileURLToPath(import.meta.url)),'..');
const build=spawnSync(process.execPath,[path.join(frontend,'node_modules/next/dist/bin/next'),'build'],{cwd:frontend,stdio:'inherit',env:{...process.env,NEXT_TELEMETRY_DISABLED:'1'}});
if(build.status!==0)process.exit(build.status??1);
const parent=realpathSync(path.join(frontend,'src-tauri'));
const target=path.join(parent,'server-web');
// Resolve the exact generated child and reject redirects before recursive cleanup.
if(existsSync(target)){
  if(lstatSync(target).isSymbolicLink()||path.dirname(realpathSync(target))!==parent)throw new Error('Unsafe server web staging path');
  rmSync(target,{recursive:true});
}
cpSync(path.join(frontend,'out'),target,{recursive:true});
