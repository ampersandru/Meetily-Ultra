import { invoke } from "@tauri-apps/api/core";
/** Import is a post-call operation; 'live' is the explicit legacy inheritance setting. */
export async function importModelDefault(live: {
  provider?: string;
  model?: string;
}) {
  const post = await invoke<{ provider: string; model: string }>(
    "api_get_post_call_transcript_config",
  );
  return post.provider === "live"
    ? live
    : { provider: post.provider, model: post.model };
}
