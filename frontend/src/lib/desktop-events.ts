import * as nativeEvents from '@tauri-apps/api/event';
import {isNative} from './server-api';
import {isRemoteLibrary} from './library-session';
export * from '@tauri-apps/api/event';
export const listen:typeof nativeEvents.listen=(event,handler,options)=>(isNative()||!isRemoteLibrary())?nativeEvents.listen(event,handler,options):Promise.resolve(()=>{});
export const once:typeof nativeEvents.once=(event,handler,options)=>(isNative()||!isRemoteLibrary())?nativeEvents.once(event,handler,options):Promise.resolve(()=>{});
export const emit:typeof nativeEvents.emit=(event,payload)=>(isNative()||!isRemoteLibrary())?nativeEvents.emit(event,payload):Promise.resolve();
export const emitTo:typeof nativeEvents.emitTo=(target,event,payload)=>(isNative()||!isRemoteLibrary())?nativeEvents.emitTo(target,event,payload):Promise.resolve();
