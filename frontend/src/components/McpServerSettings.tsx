'use client';

import { useCallback, useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { toast } from 'sonner';
import { Check, Copy, KeyRound, Network, RefreshCw, Server, ShieldCheck } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Switch } from '@/components/ui/switch';

interface McpSettingsData {
  enabled: boolean;
  readOnly: boolean;
  allowLan: boolean;
  requireAuth: boolean;
  bearerToken: string;
  port: number;
}

interface McpStatusData {
  running: boolean;
  bindAddr: string;
  hostIp: string;
  url: string;
  connectionJson: string;
  lastError: string | null;
}

export function McpServerSettings() {
  const [settings, setSettings] = useState<McpSettingsData>({
    enabled: false,
    readOnly: true,
    allowLan: false,
    requireAuth: true,
    bearerToken: '',
    port: 8790,
  });
  const [status, setStatus] = useState<McpStatusData | null>(null);
  const [saving, setSaving] = useState(false);
  const [copiedToken, setCopiedToken] = useState(false);
  const [copiedConfig, setCopiedConfig] = useState(false);

  const load = useCallback(async () => {
    try {
      const [s, st] = await Promise.all([
        invoke<McpSettingsData>('get_mcp_settings'),
        invoke<McpStatusData>('get_mcp_status'),
      ]);
      setSettings(s);
      setStatus(st);
    } catch (e) {
      console.error('Failed to load MCP settings:', e);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const handleSave = async (next?: McpSettingsData) => {
    const payload = next ?? settings;
    setSaving(true);
    try {
      const st = await invoke<McpStatusData>('save_mcp_settings', { settings: payload });
      setStatus(st);
      // Reload in case backend auto-generated a bearer token
      const refreshed = await invoke<McpSettingsData>('get_mcp_settings');
      setSettings(refreshed);
      toast.success(refreshed.enabled ? `MCP server running on ${st.url}` : 'MCP server stopped');
    } catch (e) {
      toast.error(typeof e === 'string' ? e : 'Failed to update MCP server');
    } finally {
      setSaving(false);
    }
  };

  const handleGenerateToken = async () => {
    try {
      const token = await invoke<string>('generate_mcp_token');
      setSettings((prev) => ({ ...prev, bearerToken: token }));
      toast.success('Generated new random Bearer token (click Save to apply)');
    } catch (e) {
      toast.error('Failed to generate token');
    }
  };

  const copyText = async (text: string, which: 'token' | 'config') => {
    try {
      await navigator.clipboard.writeText(text);
      if (which === 'token') {
        setCopiedToken(true);
        setTimeout(() => setCopiedToken(false), 1800);
      } else {
        setCopiedConfig(true);
        setTimeout(() => setCopiedConfig(false), 1800);
      }
      toast.success(which === 'token' ? 'Token copied' : 'MCP connection JSON copied');
    } catch {
      toast.error('Clipboard copy failed');
    }
  };

  const previewHost = status?.hostIp || (settings.allowLan ? '127.0.0.1' : '127.0.0.1');
  const previewUrl = `http://${previewHost}:${settings.port}/mcp`;
  const previewJson = JSON.stringify(
    settings.requireAuth && settings.bearerToken.trim()
      ? {
          headers: { Authorization: `Bearer ${settings.bearerToken.trim()}` },
          transport: 'streamable-http',
          url: previewUrl,
        }
      : {
          transport: 'streamable-http',
          url: previewUrl,
        },
  );

  return (
    <section className="rounded-2xl border border-af-border bg-af-panel-2/40 p-5 space-y-5">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h3 className="flex items-center gap-2 text-[15px] font-semibold text-af-text">
            <Server className="h-4 w-4 text-af-accent" />
            MCP Server (Streamable HTTP)
          </h3>
          <p className="mt-1 text-[13px] text-af-text-3">
            Connect Meetily Ultra to your AI harness to search and ask questions about past meeting transcripts and notes.
          </p>
        </div>
        <span
          className={`inline-flex items-center rounded-full px-2.5 py-0.5 text-xs font-medium ${
            status?.running
              ? 'bg-af-success/15 text-af-success'
              : 'bg-[var(--af-panel-2)] text-[var(--af-text-3)]'
          }`}
        >
          {status?.running ? `Running (${status.bindAddr})` : 'Stopped'}
        </span>
      </div>

      <div className="space-y-3">
        <div className="flex items-center justify-between rounded-xl border border-af-border bg-af-panel px-4 py-3">
          <div>
            <div className="text-[13px] font-medium text-af-text">Enable MCP server</div>
            <div className="text-[12px] text-af-text-3">Expose Streamable HTTP endpoint at /mcp</div>
          </div>
          <Switch
            checked={settings.enabled}
            onCheckedChange={(checked) => setSettings((prev) => ({ ...prev, enabled: checked }))}
          />
        </div>

        <div className="flex items-center justify-between rounded-xl border border-af-border bg-af-panel px-4 py-3">
          <div className="flex items-start gap-2.5">
            <ShieldCheck className="mt-0.5 h-4 w-4 text-af-text-3" />
            <div>
              <div className="text-[13px] font-medium text-af-text">Enable read-only agent access</div>
              <div className="text-[12px] text-af-text-3">
                Restrict MCP agents to reading/searching transcripts, summaries, notes, and people
              </div>
            </div>
          </div>
          <Switch
            checked={settings.readOnly}
            onCheckedChange={(checked) => setSettings((prev) => ({ ...prev, readOnly: checked }))}
          />
        </div>

        <div className="flex items-center justify-between rounded-xl border border-af-border bg-af-panel px-4 py-3">
          <div className="flex items-start gap-2.5">
            <Network className="mt-0.5 h-4 w-4 text-af-text-3" />
            <div>
              <div className="text-[13px] font-medium text-af-text">Allow local-network access</div>
              <div className="text-[12px] text-af-text-3">
                Bind to 0.0.0.0 so other machines on your LAN can reach Meetily Ultra (otherwise 127.0.0.1 only)
              </div>
            </div>
          </div>
          <Switch
            checked={settings.allowLan}
            onCheckedChange={(checked) => setSettings((prev) => ({ ...prev, allowLan: checked }))}
          />
        </div>

        <div className="flex items-center justify-between rounded-xl border border-af-border bg-af-panel px-4 py-3">
          <div className="flex items-start gap-2.5">
            <KeyRound className="mt-0.5 h-4 w-4 text-af-text-3" />
            <div>
              <div className="text-[13px] font-medium text-af-text">Require HTTP Bearer authentication</div>
              <div className="text-[12px] text-af-text-3">
                Require Authorization: Bearer &lt;token&gt; on every MCP request
              </div>
            </div>
          </div>
          <Switch
            checked={settings.requireAuth}
            onCheckedChange={(checked) => setSettings((prev) => ({ ...prev, requireAuth: checked }))}
          />
        </div>
      </div>

      {/* Port + Bearer token */}
      <div className="grid gap-3 sm:grid-cols-3">
        <div>
          <label className="block text-[12px] font-medium text-af-text-2 mb-1">Port</label>
          <input
            type="number"
            min={1024}
            max={65535}
            value={settings.port}
            onChange={(e) =>
              setSettings((prev) => ({
                ...prev,
                port: Math.max(1024, Math.min(65535, Number(e.target.value) || 8790)),
              }))
            }
            className="w-full rounded-lg border border-af-border bg-af-panel px-3 py-1.5 text-[13px] font-mono text-af-text"
          />
        </div>

        <div className="sm:col-span-2">
          <label className="block text-[12px] font-medium text-af-text-2 mb-1">Bearer Token</label>
          <div className="flex gap-2">
            <input
              type="text"
              value={settings.bearerToken}
              onChange={(e) => setSettings((prev) => ({ ...prev, bearerToken: e.target.value }))}
              placeholder="Click Generate to create a random token"
              className="min-w-0 flex-1 rounded-lg border border-af-border bg-af-panel px-3 py-1.5 text-[13px] font-mono text-af-text"
            />
            <Button size="sm" variant="secondary" onClick={handleGenerateToken} title="Generate random token">
              <RefreshCw className="mr-1 h-3.5 w-3.5" />
              Generate
            </Button>
            <Button
              size="sm"
              variant="secondary"
              disabled={!settings.bearerToken}
              onClick={() => copyText(settings.bearerToken, 'token')}
              title="Copy token"
            >
              {copiedToken ? <Check className="h-3.5 w-3.5" /> : <Copy className="h-3.5 w-3.5" />}
            </Button>
          </div>
        </div>
      </div>

      {/* Connection JSON preview + Copy */}
      <div className="rounded-xl border border-af-border bg-af-panel p-3.5 space-y-2">
        <div className="flex items-center justify-between gap-2">
          <span className="text-[12px] font-medium text-af-text-2">MCP Connection Config</span>
          <Button size="sm" variant="secondary" onClick={() => copyText(previewJson, 'config')}>
            {copiedConfig ? (
              <>
                <Check className="mr-1.5 h-3.5 w-3.5" />
                Copied
              </>
            ) : (
              <>
                <Copy className="mr-1.5 h-3.5 w-3.5" />
                Copy MCP Config
              </>
            )}
          </Button>
        </div>
        <pre className="overflow-x-auto rounded-lg bg-af-panel-2 p-2.5 text-[11px] font-mono text-af-text-2">
          {previewJson}
        </pre>
        {status?.lastError && (
          <p className="text-[12px] text-red-400">{status.lastError}</p>
        )}
      </div>

      <div className="flex justify-end">
        <Button size="sm" onClick={() => handleSave()} disabled={saving}>
          {saving ? 'Applying...' : 'Save & Apply MCP Settings'}
        </Button>
      </div>
    </section>
  );
}
