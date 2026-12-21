// Receipt presence and a completed parser job do not prove visual vectors exist.
export const isVisualAttachment=(a:{kind?:string;name?:string;filename?:string})=>['image','video'].includes(a.kind??'')||/\.(png|jpe?g|webp|avif|gif|heic|heif|tiff?|bmp|mp4|webm|mkv|mov|avi)$/i.test(a.name??a.filename??'');
export function attachmentIndexStatus(asset:{kind?:string;name?:string},receipt:any){
 if(['queued','running','failed','cancel_requested','canceled'].includes(receipt?.jobState))return receipt.jobState;
 if(!receipt?.indexedAt)return 'stored';
 if(isVisualAttachment(asset)&&!(receipt.visualVersion>=1&&receipt.visualEmbedded>0))return 'visual reindex needed';
 if(receipt.chunkCount===0)return 'no searchable content';
 return 'indexed';
}
export async function requireVisualIndex(request:<T>(path:string)=>Promise<T>,assetId?:string){
 const caps=await request<any>('api/v1/capabilities');
 if(caps?.features?.visual_index_version>=1)return;
 // The first visual-capable server predates the explicit capability bit.
 if(assetId){const receipt=await request<any>(`api/v1/assets/${encodeURIComponent(assetId)}/index`);if(Object.hasOwn(receipt,'visualVersion'))return;}
 throw new Error('This server is running the older OCR-only indexer. Rebuild and restart the Meetily server from the current PR7 source, then reindex these pictures/videos. Updating the Windows client alone does not update the server.');
}

/** Match the native attachment DTO's media categories, rather than file extensions. */
export function serverAttachmentKind(name:string,kind?:string){
 if(kind==='image'||/\.(png|jpe?g|gif|webp|avif|bmp|tiff?|heic|heif)$/i.test(name))return 'image';
 if(kind==='video'||/\.(mp4|webm|mov|mkv|avi)$/i.test(name))return 'video';
 return name.split('.').pop()?.toLowerCase()??'file';
}
