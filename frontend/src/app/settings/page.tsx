'use client';
import {DeviceModelSource,deviceAiRequest} from '@/components/DeviceModelSource';
import {LocalStorageUsage} from '@/components/server/LocalStorageUsage';
import {ServerUsers} from '@/components/server/ServerUsers';
import {ServerModels} from '@/components/server/ServerModels';
import {ClientTranscriptionSettings} from '@/components/server/ClientModeSettings';
import {AudioCompressionSettings} from '@/components/server/AudioCompressionSettings';
import {MeetingMigration} from '@/components/server/MeetingMigration';

/**
 * Settings, laid out like the rest of the app: sections down the left, the
 * chosen one on the right. `/settings?section=transcription` opens a section
 * directly (the home page's setup line and the command bar link here).
 */
import { Suspense, useCallback, useEffect, useState } from 'react';
import {isRemoteLibrary,librarySession} from '@/lib/library-session';
import {serverApi} from '@/lib/server-api';
import {ServerVoiceLab} from '@/components/server/ServerVoiceLab';
import {ServerVoiceSettings,ServerModelSection,ServerDisplaySettings,ServerMcpSettings} from '@/components/server/ServerSettings';
import { usePathname, useRouter, useSearchParams } from 'next/navigation';
import { invoke } from '@/lib/desktop-api';
import { AudioLines, Cpu, FileAudio, Fingerprint, FlaskConical, Info, Mic, Radar, Search, Settings2, Sparkles, type LucideIcon } from 'lucide-react';
import { cn } from '@/lib/utils';
import { useConfig } from '@/contexts/ConfigContext';
import { useImportDialog } from '@/contexts/ImportDialogContext';
import { Button } from '@/components/ui/button';
import { PreferenceSettings } from '@/components/PreferenceSettings';
import { ServerConnectionSettings } from '@/components/ServerConnectionSettings';
import { ClientModeSettings } from '@/components/server/ClientModeSettings';
import { HostServerSettings } from '@/components/server/HostServerSettings';
import { RecordingSettings } from '@/components/RecordingSettings';
import { TranscriptSettings } from '@/components/TranscriptSettings';
import { LiveGuestFilterSetting } from '@/components/LiveGuestFilterSetting';
import { DiarizationSettings } from '@/components/DiarizationSettings';
import { SummaryModelSettings,SummaryPreferences } from '@/components/SummaryModelSettings';
import { MeetingDetectionSettings } from '@/components/MeetingDetectionSettings';
import { OptionalModelDownloads } from '@/components/OptionalModelDownloads';
import { LocalStackStatus } from '@/components/LocalStackStatus';
import { McpServerSettings } from '@/components/McpServerSettings';
import {TransferCleanupSettings} from '@/components/server/TransferCleanupSettings';
import {ServerIndexSettings} from '@/components/server/ServerIndexSettings';
import {ServerStorageUsage} from '@/components/server/ServerStorageUsage';
import { SearchSettings } from '@/components/SearchSettings';
import { AboutSettings } from '@/components/AboutSettings';
import { VoiceProfilesSettings } from '@/components/VoiceProfilesSettings';
import { LabsSettings } from '@/components/LabsSettings';
import { AppAudioCard } from '@/components/recording/AppAudioSource';

type SectionId = 'general' | 'recording' | 'transcription' | 'voices' | 'summaries' | 'search' | 'detection' | 'remote' | 'admin' | 'local' | 'labs' | 'about';

const SECTIONS: Array<{ id: SectionId; label: string; hint: string; description: string; icon: LucideIcon }> = [
  { id: 'general', label: 'General', hint: 'Theme, name, notifications', description: 'How Meetily Ultra looks, what it calls you, and where it keeps your files.', icon: Settings2 },
  { id: 'recording', label: 'Recording', hint: 'Saving, computer audio', description: 'How recordings are saved, and which computer audio they capture.', icon: Mic },
  { id: 'transcription', label: 'Transcription', hint: 'Speech models, speakers', description: 'The speech models that write the transcript, and telling voices apart.', icon: AudioLines },
  { id: 'voices', label: 'Voice Profiles', hint: 'Optional beta voice matching', description: 'Opt-in beta voice suggestions and saved samples. Matches do not verify identity.', icon: Fingerprint },
  { id: 'summaries', label: 'Summaries', hint: 'Model, language', description: 'Which AI model writes summaries and answers Ask AI, and in what language.', icon: Sparkles },
  { id: 'search', label: 'Embedding Model', hint: 'Text, images, video, OCR', description: 'Configure text, image, video frame and OCR indexing with local or remote EmbeddingGemma 2, and choose your search method.', icon: Search },
  { id: 'detection', label: 'Meeting detection', hint: 'Prompt to record', description: 'Get a prompt to record when a call starts in another app.', icon: Radar },
  { id: 'remote', label: 'AI endpoints', hint: 'Endpoint catalog', description: 'Shared server endpoints and task assignments.', icon: Cpu },
  { id: 'admin', label: 'Admin', hint: 'Server accounts and policies', description: 'Manage users, quotas and compression requirements.', icon: Settings2 },
  { id: 'local', label: 'Local AI', hint: 'Runtime status, MCP', description: 'On-device engines for transcription, summaries, embeddings, and the local MCP server.', icon: Cpu },
  { id: 'labs', label: 'Labs', hint: 'Experimental features', description: 'Experimental features. Each stays off until you turn it on, and may change in later versions.', icon: FlaskConical },
  { id: 'about', label: 'About', hint: 'Version, updates', description: 'Version, updates and links.', icon: Info },
];

/** Older links used tab names. */
const LEGACY_TABS: Record<string, SectionId> = {
  general: 'general',
  recording: 'recording',
  Transcriptionmodels: 'transcription',
  summaryModels: 'summaries',
  meetingDetection: 'detection',
  localStack: 'local',
  labs: 'labs',
  about: 'about',
};

const isSection = (value: string | null): value is SectionId => !!value && SECTIONS.some((section) => section.id === value);

function ImportCard() {
  const { openImportDialog } = useImportDialog();
  return (
    <div className="flex flex-wrap items-center gap-4 rounded-2xl border border-af-border bg-af-panel-2/40 p-5">
      <span className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-af-accent/[0.12] text-af-accent">
        <FileAudio className="h-5 w-5" />
      </span>
      <div className="min-w-0 flex-1">
        <h3 className="text-[15px] font-semibold text-af-text">Import a recording</h3>
        <p className="mt-0.5 text-[13px] leading-relaxed text-af-text-3">
          Transcribe an audio file you already have. You can also drop a file anywhere in the window.
        </p>
      </div>
      <Button variant="secondary" size="sm" onClick={() => openImportDialog()}>
        Choose a file
      </Button>
    </div>
  );
}

function SettingsInner() {
  const router = useRouter();
  const pathname = usePathname();
  const params = useSearchParams();
  const helper=isRemoteLibrary();
  const session=librarySession();
  const serverRequest=useCallback(<T,>(path:string,method='GET',body?:unknown)=>serverApi.request<T>(session!,path,method,body),[session]);
  const { transcriptModelConfig, setTranscriptModelConfig } = useConfig();
  const [active, setActive] = useState<SectionId>('general');

  useEffect(() => {
    const requested = params.get('section');
    if (isSection(requested)) {
      setActive(requested);
      return;
    }
    const legacy = sessionStorage.getItem('meetily-settings-tab');
    if (legacy) {
      sessionStorage.removeItem('meetily-settings-tab');
      if (LEGACY_TABS[legacy]) setActive(LEGACY_TABS[legacy]);
    }
  }, [params]);

  useEffect(() => {
    invoke<{ provider?: string; model?: string; apiKey?: string | null } | null>('api_get_transcript_config')
      .then((config) => {
        if (!config) return;
        setTranscriptModelConfig({
          provider: (config.provider || 'localWhisper') as typeof transcriptModelConfig.provider,
          model: config.model || 'large-v3',
          apiKey: config.apiKey || null,
        });
      })
      .catch((error) => console.error('Failed to load transcript config:', error));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [setTranscriptModelConfig]);

  const choose = (id: SectionId) => {
    setActive(id);
    router.replace(`${pathname}?section=${id}`, { scroll: false });
  };

  const section = SECTIONS.find((entry) => entry.id === active) ?? SECTIONS[0];

  return (
    <div className="flex h-full min-h-0 bg-af-panel">
      <nav aria-label="Settings sections" className="w-60 shrink-0 overflow-y-auto border-r border-af-border px-3 pb-6 pt-8">
        <h1 className="px-3 text-lg font-semibold tracking-tight text-af-text">Settings</h1>
        <ul className="mt-4 space-y-0.5">
          {SECTIONS.filter(section=>section.id!=='admin'||helper&&session?.user.role==='admin').filter(section=>!helper||['general','recording','transcription','detection','search','voices','summaries','remote','admin','local','labs','about'].includes(section.id)).map(({ id, label, hint, icon: Icon }) => {
            const selected = id === active;
            return (
              <li key={id}>
                <button
                  type="button"
                  onClick={() => choose(id)}
                  aria-current={selected ? 'page' : undefined}
                  className={cn(
                    'group/nav flex w-full items-center gap-3 rounded-xl px-3 py-2 text-left transition-[background-color,color] duration-150',
                    selected ? 'bg-af-active text-af-text' : 'text-af-text-2 hover:bg-af-hover hover:text-af-text',
                  )}
                >
                  <Icon className={cn('h-4 w-4 shrink-0 transition-colors', selected ? 'text-af-accent' : 'text-af-text-3 group-hover/nav:text-af-text-2')} />
                  <span className="min-w-0">
                    <span className="block truncate text-[13px] font-medium">{label}</span>
                    <span className="block truncate text-[11px] text-af-text-4">{hint}</span>
                  </span>
                </button>
              </li>
            );
          })}
        </ul>
      </nav>

      <main key={active} className="min-w-0 flex-1 overflow-y-auto">
        <div key={section.id} className="mx-auto w-full max-w-3xl px-8 pb-24 pt-10 animate-af-rise">
          <header className="mb-6">
            <h2 className="text-xl font-semibold tracking-tight text-af-text">{section.label}</h2>
            <p className="mt-1 text-sm text-af-text-3">{section.description}</p>
          </header>
          <div className="af-settings space-y-5">
            {active === 'general' && <>{helper?<><ServerStorageUsage request={serverRequest}/><ServerDisplaySettings/></>:<><LocalStorageUsage/><PreferenceSettings afterIdentity={<HostServerSettings/>}/></>}<ServerConnectionSettings/><MeetingMigration/><AudioCompressionSettings/></>}
            {active === 'recording' && (
              <>
                <RecordingSettings />{helper&&<TransferCleanupSettings/>}
                <AppAudioCard />
                <ImportCard />
              </>
            )}
            {active === 'transcription' && (
              <>
                <ClientModeSettings />
                <TranscriptSettings transcriptModelConfig={transcriptModelConfig} setTranscriptModelConfig={setTranscriptModelConfig} />
                <DiarizationSettings />
                <OptionalModelDownloads allowUninstall />
              </>
            )}
            {active === 'summaries' && (helper?<><ServerModelSection task="summary"/><ServerModelSection task="tts"/><details className="rounded-xl border border-af-border p-5"><summary className="cursor-pointer font-medium">On this computer · local summary models</summary><p className="my-3 text-sm text-af-text-3">Download and configure built-in AI or your own endpoint for this computer’s local library. Server-library summaries use the model selected above.</p><DeviceModelSource task="summary"><SummaryModelSettings localOnly deviceOnly/></DeviceModelSource></details></>:<><SummaryPreferences/><DeviceModelSource task="summary"><SummaryModelSettings localOnly deviceOnly/></DeviceModelSource></>)}
            {active === 'search' && (
              <>
                {helper?<><ServerModelSection task="embed"/><ServerIndexSettings/><details className="rounded-xl border border-af-border p-5"><summary className="cursor-pointer font-medium">On this computer · Embedding Model</summary><p className="my-3 text-sm text-af-text-3">Configure EmbeddingGemma 2 or an endpoint for this computer’s local library. Server-library indexing uses the model selected above.</p><DeviceModelSource task="embed"><SearchSettings localOnly deviceOnly/></DeviceModelSource></details></> :<DeviceModelSource task="embed"><SearchSettings localOnly/></DeviceModelSource>}
              </>
            )}
            {active === 'detection' && <MeetingDetectionSettings />}
            {active==='remote'&&(helper&&params.get('scope')!=='device'?(session?.user.role==='admin'?<ServerModels request={serverRequest}/>:<p>An administrator manages the shared Remote AI endpoints.</p>):<><p className="text-sm text-af-text-3">Endpoints saved on this computer for its local library.</p><ServerModels request={deviceAiRequest} device/></>)}
            {active==='admin'&&(helper&&session?.user.role==='admin'?<ServerUsers request={serverRequest}/>:<p>Connect as a server administrator to manage accounts.</p>)}
            {active === 'local' && (
              <>
                <LocalStackStatus afterStack={helper?<ServerMcpSettings/>:<McpServerSettings />}/>
              </>
            )}
            {active === 'voices' && (helper?<ServerVoiceSettings/>:<VoiceProfilesSettings />)}
            {active === 'labs' && <><LabsSettings /></>}
            {active === 'about' && <AboutSettings />}
          </div>
        </div>
      </main>
    </div>
  );
}

export default function SettingsPage() {
  return (
    <Suspense fallback={<div className="h-full bg-af-panel" />}>
      <SettingsInner />
    </Suspense>
  );
}
