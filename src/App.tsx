import { useState, useEffect, useMemo } from 'react';
import {
  Terminal,
  Cpu,
  Sliders,
  Code2,
  Layers,
  Copy,
  Check,
  RotateCcw,
  Activity,
  ChevronRight,
  ChevronLeft,
  ShieldCheck,
  Sparkles,
  Gauge,
  HardDrive,
} from 'lucide-react';
import {
  MENU_ITEMS,
  SHADER_SAMPLES,
  HLE_MODULES,
} from './data/victoryData';

type TabId = 'f1-menu' | 'f3-panel' | 'shader-translator' | 'hle-census';

export default function App() {
  const [activeTab, setActiveTab] = useState<TabId>('f1-menu');

  // Initialize settings state from MENU_ITEMS default (first value)
  const [settings, setSettings] = useState<Record<string, string>>(() => {
    const initial: Record<string, string> = {};
    for (const item of MENU_ITEMS) {
      initial[item.varName] = item.values[0]?.value ?? '';
    }
    return initial;
  });

  const [selectedIndex, setSelectedIndex] = useState<number>(0);
  const [categoryFilter, setCategoryFilter] = useState<string>('all');
  const [copiedConfig, setCopiedConfig] = useState<boolean>(false);
  const [copiedCmd, setCopiedCmd] = useState<boolean>(false);

  // Shader workbench state
  const [selectedShaderHash, setSelectedShaderHash] = useState<string>(
    SHADER_SAMPLES[0].hash
  );
  const [customGfx10, setCustomGfx10] = useState<string>('');
  const [isCustomMode, setIsCustomMode] = useState<boolean>(false);

  // HLE Census state
  const [hleSearch, setHleSearch] = useState<string>('');
  const [strictMode, setStrictMode] = useState<boolean>(false);

  // Filtered F1 menu items (respecting Series X vs Series S picture row rule from menu.rs)
  const visibleMenuItems = useMemo(() => {
    const consoleMode = settings['VICTORY_MENU_CONSOLE'] || 'series-x';
    return MENU_ITEMS.filter((item) => {
      if (consoleMode === 'series-x' && item.varName === 'VICTORY_MENU_S_RES') {
        return false;
      }
      if (consoleMode === 'series-s' && item.varName === 'VICTORY_MENU_RES') {
        return false;
      }
      if (categoryFilter !== 'all' && item.category !== categoryFilter) {
        return false;
      }
      return true;
    });
  }, [settings, categoryFilter]);

  const activeItem =
    visibleMenuItems[Math.min(selectedIndex, visibleMenuItems.length - 1)] ||
    visibleMenuItems[0];

  const cycleSetting = (varName: string, dir: 1 | -1) => {
    const spec = MENU_ITEMS.find((i) => i.varName === varName);
    if (!spec) return;
    const currentVal = settings[varName] ?? spec.values[0].value;
    const idx = spec.values.findIndex((v) => v.value === currentVal);
    const nextIdx =
      (idx + dir + spec.values.length) % spec.values.length;
    setSettings((prev) => ({
      ...prev,
      [varName]: spec.values[nextIdx].value,
    }));
  };

  const resetDefaults = () => {
    const initial: Record<string, string> = {};
    for (const item of MENU_ITEMS) {
      initial[item.varName] = item.values[0]?.value ?? '';
    }
    setSettings(initial);
  };

  // Keyboard navigation for F1 Menu
  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (
        document.activeElement?.tagName === 'INPUT' ||
        document.activeElement?.tagName === 'TEXTAREA'
      ) {
        return;
      }
      if (e.key === 'F1') {
        e.preventDefault();
        setActiveTab('f1-menu');
      } else if (e.key === 'F3') {
        e.preventDefault();
        setActiveTab('f3-panel');
      } else if (activeTab === 'f1-menu') {
        if (e.key === 'ArrowDown') {
          e.preventDefault();
          setSelectedIndex((prev) =>
            Math.min(prev + 1, visibleMenuItems.length - 1)
          );
        } else if (e.key === 'ArrowUp') {
          e.preventDefault();
          setSelectedIndex((prev) => Math.max(prev - 1, 0));
        } else if (e.key === 'ArrowRight' && activeItem) {
          e.preventDefault();
          cycleSetting(activeItem.varName, 1);
        } else if (e.key === 'ArrowLeft' && activeItem) {
          e.preventDefault();
          cycleSetting(activeItem.varName, -1);
        }
      }
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [activeTab, visibleMenuItems, activeItem]);

  // Derived performance metrics based on current F1 settings (matching README-foxhound & panel.rs)
  const perfMetrics = useMemo(() => {
    const isSeriesS = settings['VICTORY_MENU_CONSOLE'] === 'series-s';
    const dlss = settings['VICTORY_MENU_DLSS'] || 'quality';
    const fgMult = Number(settings['VICTORY_MENU_FRAMEGEN'] || '2');
    const rayTracing = settings['VICTORY_BVH_BUILDER'] === '1';
    const leaveOut =
      settings['VICTORY_LEAVE_OUT'] === '02384a60fda6f2d0,731a39171b568298';
    const thinLists = settings['VICTORY_THIN'] === '1';
    const relayStage = Number(settings['VICTORY_RELAY'] || '2');

    let cpuMs = 31.8;
    if (!thinLists) cpuMs += 4.2;
    if (relayStage === 0) cpuMs += 7.5;
    if (isSeriesS) cpuMs -= 3.4;

    let gpuMs = isSeriesS ? 18.5 : 26.4;
    if (dlss === 'performance') gpuMs *= 0.84;
    else if (dlss === 'ultraperformance') gpuMs *= 0.72;
    else if (dlss === 'dlaa' || dlss === 'off') gpuMs *= 1.32;

    if (!leaveOut) gpuMs += 5.6; // Decal heap defrag + heat haze cost from docs
    if (rayTracing) {
      gpuMs = 285.0; // ~3.5 fps when BVH builder is active
      cpuMs = 95.0;
    }

    const frameMs = Math.max(cpuMs, gpuMs);
    const nativeFps = 1000 / frameMs;
    const effectiveMult = fgMult > 0 ? fgMult : 1;
    const presentedFps = nativeFps * effectiveMult;
    const vramGb = isSeriesS ? 5.8 : rayTracing ? 11.4 : 8.1;
    const ramGb = isSeriesS ? 18.2 : 24.6;

    let advisorLine =
      'ADVISOR: CPU RECORDING SETS THE PACE (THIN=ON, RELAY=2 ACTIVE)';
    if (rayTracing) {
      advisorLine =
        'ADVISOR: RAY TRACING (VICTORY_BVH_BUILDER=1) LIMITS FPS TO ~3.5 FPS — TURN OFF FOR LIGHT ESTIMATE';
    } else if (!leaveOut) {
      advisorLine =
        'ADVISOR: FACE RELOCATION & HEAT HAZE ADD +5.6 MS GPU/FRAME — SET TO LEFT OUT';
    } else if (!thinLists) {
      advisorLine =
        'ADVISOR: THIN LISTS OFF ADDS +4.2 MS CPU SUBMISSION TIME — ENABLE THIN LISTS';
    } else if (gpuMs > cpuMs) {
      advisorLine =
        'ADVISOR: GPU SHADER EXECUTION SETS THE PACE — LOWER DLSS MODE OR TRY SERIES S PROFILE';
    }

    return {
      cpuMs: cpuMs.toFixed(1),
      gpuMs: gpuMs.toFixed(1),
      frameMs: frameMs.toFixed(1),
      nativeFps: nativeFps.toFixed(1),
      presentedFps: presentedFps.toFixed(1),
      effectiveMult,
      vramGb: vramGb.toFixed(1),
      ramGb: ramGb.toFixed(1),
      advisorLine,
    };
  }, [settings]);

  // Formatted victory-settings.txt output
  const settingsFileContent = useMemo(() => {
    const lines = [
      '# victory-settings.txt — Generated by VIctory-NVIDIA F1 Configurator',
      '# Read by victory.exe play and scripts\\play-foxhound.ps1',
      '',
    ];
    for (const item of MENU_ITEMS) {
      const val = settings[item.varName] ?? '';
      lines.push(`${item.varName}=${val}`);
    }
    return lines.join('\n');
  }, [settings]);

  const cliCommand = useMemo(() => {
    const consoleArg = settings['VICTORY_MENU_CONSOLE'] || 'series-x';
    const dlss = settings['VICTORY_MENU_DLSS'] || 'quality';
    const fg = settings['VICTORY_MENU_FRAMEGEN'] || '2';
    const fps = settings['VICTORY_MENU_FPS'] || '1000';
    return `victory.exe play --console ${consoleArg} --set VICTORY_MENU_DLSS=${dlss} --set VICTORY_MENU_FRAMEGEN=${fg} --set VICTORY_MENU_FPS=${fps}`;
  }, [settings]);

  const selectedShader =
    SHADER_SAMPLES.find((s) => s.hash === selectedShaderHash) ||
    SHADER_SAMPLES[0];

  const copyToClipboard = (text: string, type: 'config' | 'cmd') => {
    navigator.clipboard.writeText(text);
    if (type === 'config') {
      setCopiedConfig(true);
      setTimeout(() => setCopiedConfig(false), 2000);
    } else {
      setCopiedCmd(true);
      setTimeout(() => setCopiedCmd(false), 2000);
    }
  };

  return (
    <div className="min-h-screen bg-zinc-950 text-zinc-100 flex flex-col font-sans">
      {/* Top Advisor & Runtime Status Bar */}
      <div className="bg-zinc-900/90 border-b border-zinc-800 px-4 py-2 text-xs font-mono flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-3">
          <span className="inline-flex items-center gap-1.5 px-2 py-0.5 rounded bg-emerald-500/15 text-emerald-400 border border-emerald-500/30 font-semibold">
            <span className="w-1.5 h-1.5 rounded-full bg-emerald-400 animate-pulse" />
            VICTORY-NVIDIA v1.0.2.1
          </span>
          <span className="text-zinc-300">
            {perfMetrics.presentedFps} FPS ({perfMetrics.nativeFps} NATIVE ×{' '}
            {perfMetrics.effectiveMult}X FG) · {perfMetrics.frameMs} MS
          </span>
        </div>
        <div className="text-amber-300/90 truncate max-w-2xl">
          {perfMetrics.advisorLine}
        </div>
      </div>

      {/* Main Header */}
      <header className="border-b border-zinc-800/80 bg-zinc-950/80 backdrop-blur sticky top-0 z-20">
        <div className="max-w-7xl mx-auto px-4 sm:px-6 py-4 flex flex-col md:flex-row md:items-center md:justify-between gap-4">
          <div>
            <div className="flex items-center gap-2.5">
              <Terminal className="w-6 h-6 text-emerald-400" />
              <h1 className="text-xl font-bold tracking-tight text-white">
                VIctory-NVIDIA Runtime &amp; Shader Workbench
              </h1>
            </div>
            <p className="text-xs text-zinc-400 mt-1">
              Native Xbox Series X|S x86-64 Compatibility Layer · D3D12.X to Host
              D3D12 + Streamline DLSS/FSR 3 · GFX10 RDNA2 to SM 6.6 DXIL
            </p>
          </div>

          {/* Navigation Tabs */}
          <nav className="flex flex-wrap gap-1.5 bg-zinc-900 p-1 rounded-lg border border-zinc-800">
            <button
              onClick={() => setActiveTab('f1-menu')}
              className={`flex items-center gap-1.5 px-3 py-1.5 rounded-md text-xs font-medium transition-colors cursor-pointer ${
                activeTab === 'f1-menu'
                  ? 'bg-emerald-500/20 text-emerald-300 border border-emerald-500/40'
                  : 'text-zinc-400 hover:text-zinc-200'
              }`}
            >
              <Sliders className="w-3.5 h-3.5" />
              F1 Settings Menu
            </button>
            <button
              onClick={() => setActiveTab('f3-panel')}
              className={`flex items-center gap-1.5 px-3 py-1.5 rounded-md text-xs font-medium transition-colors cursor-pointer ${
                activeTab === 'f3-panel'
                  ? 'bg-emerald-500/20 text-emerald-300 border border-emerald-500/40'
                  : 'text-zinc-400 hover:text-zinc-200'
              }`}
            >
              <Activity className="w-3.5 h-3.5" />
              F3 Telemetry Panel
            </button>
            <button
              onClick={() => setActiveTab('shader-translator')}
              className={`flex items-center gap-1.5 px-3 py-1.5 rounded-md text-xs font-medium transition-colors cursor-pointer ${
                activeTab === 'shader-translator'
                  ? 'bg-emerald-500/20 text-emerald-300 border border-emerald-500/40'
                  : 'text-zinc-400 hover:text-zinc-200'
              }`}
            >
              <Code2 className="w-3.5 h-3.5" />
              RDNA2 → DXIL Translator
            </button>
            <button
              onClick={() => setActiveTab('hle-census')}
              className={`flex items-center gap-1.5 px-3 py-1.5 rounded-md text-xs font-medium transition-colors cursor-pointer ${
                activeTab === 'hle-census'
                  ? 'bg-emerald-500/20 text-emerald-300 border border-emerald-500/40'
                  : 'text-zinc-400 hover:text-zinc-200'
              }`}
            >
              <Layers className="w-3.5 h-3.5" />
              HLE Import Census
            </button>
          </nav>
        </div>
      </header>

      {/* Main Content */}
      <main className="flex-1 max-w-7xl w-full mx-auto px-4 sm:px-6 py-6">
        {/* TAB 1: F1 SETTINGS MENU & CONFIGURATOR */}
        {activeTab === 'f1-menu' && (
          <div className="grid grid-cols-1 lg:grid-cols-12 gap-6">
            {/* Left: Authentic F1 In-Game Overlay Simulator (crates/victory-gpu/src/host/menu.rs) */}
            <div className="lg:col-span-7 flex flex-col gap-4">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  <span className="text-xs font-mono uppercase tracking-wider text-zinc-400">
                    crates/victory-gpu/src/host/menu.rs (60×29 5×7 Bitmap Grid)
                  </span>
                </div>
                <div className="flex items-center gap-1.5">
                  {(
                    [
                      ['all', 'All (32)'],
                      ['upscaling', 'DLSS / FG'],
                      ['display', 'Display'],
                      ['rendering', 'Lighting / RT'],
                      ['submission', 'GPU Queue'],
                      ['input', 'Input'],
                    ] as const
                  ).map(([cat, label]) => (
                    <button
                      key={cat}
                      onClick={() => {
                        setCategoryFilter(cat);
                        setSelectedIndex(0);
                      }}
                      className={`px-2 py-1 rounded text-xs font-mono cursor-pointer transition-colors ${
                        categoryFilter === cat
                          ? 'bg-zinc-800 text-emerald-400 border border-zinc-700'
                          : 'text-zinc-400 hover:text-zinc-200'
                      }`}
                    >
                      {label}
                    </button>
                  ))}
                </div>
              </div>

              {/* Black HUD Overlay Box */}
              <div className="bg-black border-2 border-zinc-700 rounded-lg p-5 font-mono text-xs shadow-2xl select-none">
                <div className="flex items-center justify-between text-white font-bold border-b border-zinc-800 pb-2 mb-2">
                  <span>VICTORY SETTINGS (F1 HIDES)</span>
                  <span className="text-zinc-400 font-normal">
                    UP/DOWN PICK · LEFT/RIGHT CHANGE
                  </span>
                </div>

                {/* Settings Rows */}
                <div className="space-y-1 max-h-[380px] overflow-y-auto pr-1">
                  {visibleMenuItems.map((item, idx) => {
                    const isSelected = idx === selectedIndex;
                    const currentVal =
                      settings[item.varName] ?? item.values[0].value;
                    const currentLabel =
                      item.values.find((v) => v.value === currentVal)?.label ??
                      currentVal;

                    return (
                      <div
                        key={item.varName}
                        onClick={() => setSelectedIndex(idx)}
                        className={`flex items-center justify-between px-2.5 py-1.5 rounded cursor-pointer transition-colors ${
                          isSelected
                            ? 'bg-zinc-900 text-white ring-1 ring-emerald-500/50'
                            : 'text-zinc-300 hover:bg-zinc-950'
                        }`}
                      >
                        <div className="flex items-center gap-2">
                          <span
                            className={`w-3 inline-block ${
                              isSelected ? 'text-emerald-400' : 'text-transparent'
                            }`}
                          >
                            ▶
                          </span>
                          <span className="tracking-wide">{item.label}</span>
                          {item.live && (
                            <span className="text-[10px] px-1.5 py-0.2 bg-emerald-500/15 text-emerald-400 rounded border border-emerald-500/30">
                              LIVE
                            </span>
                          )}
                        </div>

                        <div className="flex items-center gap-2">
                          <button
                            onClick={(e) => {
                              e.stopPropagation();
                              setSelectedIndex(idx);
                              cycleSetting(item.varName, -1);
                            }}
                            className="p-0.5 text-zinc-500 hover:text-white cursor-pointer"
                            title="Previous value"
                          >
                            <ChevronLeft className="w-3.5 h-3.5" />
                          </button>
                          <span
                            className={`min-w-[140px] text-right font-semibold ${
                              isSelected ? 'text-emerald-300' : 'text-zinc-200'
                            }`}
                          >
                            {currentLabel}
                          </span>
                          <button
                            onClick={(e) => {
                              e.stopPropagation();
                              setSelectedIndex(idx);
                              cycleSetting(item.varName, 1);
                            }}
                            className="p-0.5 text-zinc-500 hover:text-white cursor-pointer"
                            title="Next value"
                          >
                            <ChevronRight className="w-3.5 h-3.5" />
                          </button>
                        </div>
                      </div>
                    );
                  })}
                </div>

                {/* 3-Line ABOUT Box from menu.rs */}
                {activeItem && (
                  <div className="mt-4 pt-3 border-t border-zinc-800 text-zinc-300 space-y-0.5 min-h-[64px]">
                    <div className="text-[11px] text-emerald-400/90 font-semibold mb-1">
                      VARIABLE: {activeItem.varName}=
                      {`"${settings[activeItem.varName] ?? ''}"`}
                    </div>
                    {activeItem.about.map((line, i) => (
                      <div key={i} className="text-zinc-200 tracking-wide">
                        {line || '\u00A0'}
                      </div>
                    ))}
                  </div>
                )}

                <div className="mt-3 pt-2 border-t border-zinc-900 flex items-center justify-between text-[11px] text-zinc-500">
                  <span>GITHUB.COM/TRUSTNO1-CODER/VICTORY-NVIDIA</span>
                  <button
                    onClick={resetDefaults}
                    className="flex items-center gap-1 text-zinc-400 hover:text-white cursor-pointer"
                  >
                    <RotateCcw className="w-3 h-3" />
                    RESET TO PLAY DEFAULTS
                  </button>
                </div>
              </div>
            </div>

            {/* Right: Exported victory-settings.txt & Launcher Command */}
            <div className="lg:col-span-5 flex flex-col gap-4">
              <div className="bg-zinc-900/70 border border-zinc-800 rounded-lg p-4">
                <div className="flex items-center justify-between mb-2">
                  <span className="text-xs font-semibold uppercase tracking-wider text-zinc-300">
                    Launch Command (victory.exe / play-foxhound.ps1)
                  </span>
                  <button
                    onClick={() => copyToClipboard(cliCommand, 'cmd')}
                    className="flex items-center gap-1 text-xs px-2 py-1 rounded bg-zinc-800 hover:bg-zinc-700 text-zinc-200 cursor-pointer"
                  >
                    {copiedCmd ? (
                      <>
                        <Check className="w-3.5 h-3.5 text-emerald-400" />
                        Copied
                      </>
                    ) : (
                      <>
                        <Copy className="w-3.5 h-3.5" />
                        Copy CLI
                      </>
                    )}
                  </button>
                </div>
                <pre className="bg-zinc-950 border border-zinc-800 rounded p-3 text-xs font-mono text-emerald-300 overflow-x-auto">
                  {cliCommand}
                </pre>
              </div>

              <div className="bg-zinc-900/70 border border-zinc-800 rounded-lg p-4 flex-1 flex flex-col">
                <div className="flex items-center justify-between mb-2">
                  <div>
                    <span className="text-xs font-semibold uppercase tracking-wider text-zinc-300 block">
                      Generated victory-settings.txt
                    </span>
                    <span className="text-[11px] text-zinc-400">
                      Saved to %LOCALAPPDATA%\victory\victory-settings.txt
                    </span>
                  </div>
                  <button
                    onClick={() =>
                      copyToClipboard(settingsFileContent, 'config')
                    }
                    className="flex items-center gap-1 text-xs px-2.5 py-1 rounded bg-emerald-600 hover:bg-emerald-500 text-white font-medium cursor-pointer"
                  >
                    {copiedConfig ? (
                      <>
                        <Check className="w-3.5 h-3.5" />
                        Copied File
                      </>
                    ) : (
                      <>
                        <Copy className="w-3.5 h-3.5" />
                        Copy Settings
                      </>
                    )}
                  </button>
                </div>
                <pre className="bg-zinc-950 border border-zinc-800 rounded p-3 text-xs font-mono text-zinc-300 overflow-y-auto max-h-[320px] flex-1">
                  {settingsFileContent}
                </pre>
              </div>
            </div>
          </div>
        )}

        {/* TAB 2: F3 STATS PANEL & FRAME TELEMETRY */}
        {activeTab === 'f3-panel' && (
          <div className="grid grid-cols-1 lg:grid-cols-12 gap-6">
            {/* Authentic F3 Overlay Box (crates/victory-gpu/src/host/panel.rs) */}
            <div className="lg:col-span-5">
              <div className="text-xs font-mono text-zinc-400 mb-2">
                crates/victory-gpu/src/host/panel.rs (40×13 Text + 4 History
                Graphs)
              </div>
              <div className="bg-black border-2 border-zinc-700 rounded-lg p-5 font-mono text-xs space-y-1.5 shadow-2xl">
                <div className="text-emerald-400 font-bold">
                  FPS {perfMetrics.presentedFps} ({perfMetrics.frameMs} MS) · FG{' '}
                  {perfMetrics.effectiveMult}X
                </div>
                <div className="text-zinc-200">
                  TITLE {perfMetrics.nativeFps} FPS · CPU {perfMetrics.cpuMs} MS
                  · CARD {perfMetrics.gpuMs} MS
                </div>
                <div className="text-zinc-300">
                  SUBMITTED 14 LISTS (JOINED 8) · 2,840 DRAWS
                </div>
                <div className="text-zinc-300">
                  DISPATCHES 412 · INDIRECT BATCHES 96
                </div>
                <div className="text-zinc-300">
                  BARRIERS 618 (NARROW:{' '}
                  {settings['VICTORY_NARROW_BARRIERS'] === '1' ? 'ON' : 'OFF'})
                </div>
                <div className="text-zinc-300">
                  PIPELINES 3,412 CACHED · 0 COMPILING
                </div>
                <div className="text-zinc-300">
                  VRAM {perfMetrics.vramGb} / 12.0 GB · BUDGET 11.1 GB
                </div>
                <div className="text-zinc-300">
                  SYSTEM RAM {perfMetrics.ramGb} / 32.0 GB
                </div>
                <div className="text-zinc-300">
                  UPLOAD RING 48 MB/F · COPY-BACK{' '}
                  {settings['VICTORY_WC_NO_BACK'] === '1'
                    ? '0.4 MB (SKIPPED)'
                    : '64.2 MB'}
                </div>
                <div className="text-zinc-300">
                  TEXTURES 1,892 RESIDENT · BCPack 0 WAITING
                </div>
                <div className="text-zinc-300">
                  STREAMLINE DLSS:{' '}
                  {(settings['VICTORY_MENU_DLSS'] || 'quality').toUpperCase()} ·
                  PRESET{' '}
                  {(
                    settings['VICTORY_DLSS_PRESET'] || 'default'
                  ).toUpperCase()}
                </div>
                <div className="text-zinc-400">
                  F7 HARD FLUSH · F8 SOFT FLUSH · F1 MENU
                </div>

                {/* 4 Bar Graphs (FPS, CPU, RAM, VRAM) */}
                <div className="pt-3 mt-3 border-t border-zinc-800 space-y-2.5">
                  {[
                    {
                      label: 'FPS HISTORY (2 MIN)',
                      pct: Math.min(
                        100,
                        (Number(perfMetrics.presentedFps) / 120) * 100
                      ),
                    },
                    {
                      label: 'TITLE CPU TIME',
                      pct: Math.min(
                        100,
                        (Number(perfMetrics.cpuMs) / 60) * 100
                      ),
                    },
                    {
                      label: 'PROCESS RAM',
                      pct: Math.min(
                        100,
                        (Number(perfMetrics.ramGb) / 32) * 100
                      ),
                    },
                    {
                      label: 'CARD VRAM',
                      pct: Math.min(
                        100,
                        (Number(perfMetrics.vramGb) / 12) * 100
                      ),
                    },
                  ].map((g, idx) => (
                    <div key={idx}>
                      <div className="flex justify-between text-[10px] text-zinc-400 mb-1">
                        <span>{g.label}</span>
                        <span>{Math.round(g.pct)}%</span>
                      </div>
                      <div className="h-3 bg-zinc-900 rounded overflow-hidden flex items-end gap-0.5 p-0.5 border border-zinc-800">
                        {Array.from({ length: 36 }).map((_, barIdx) => {
                          const jitter =
                            Math.sin(barIdx * 0.7 + idx) * 6;
                          const heightPct = Math.max(
                            12,
                            Math.min(100, g.pct + jitter)
                          );
                          return (
                            <div
                              key={barIdx}
                              className="flex-1 bg-zinc-100"
                              style={{ height: `${heightPct}%` }}
                            />
                          );
                        })}
                      </div>
                    </div>
                  ))}
                </div>
              </div>
            </div>

            {/* Right: Present Path & Architecture Breakdown */}
            <div className="lg:col-span-7 flex flex-col gap-4">
              <div className="grid grid-cols-1 sm:grid-cols-3 gap-4">
                <div className="bg-zinc-900/70 border border-zinc-800 rounded-lg p-4">
                  <div className="flex items-center gap-2 text-zinc-400 text-xs mb-1">
                    <Gauge className="w-4 h-4 text-emerald-400" />
                    Presented Frame Rate
                  </div>
                  <div className="text-2xl font-bold font-mono text-white">
                    {perfMetrics.presentedFps} FPS
                  </div>
                  <div className="text-xs text-zinc-400 mt-1">
                    Native {perfMetrics.nativeFps} FPS ×{' '}
                    {perfMetrics.effectiveMult}x FrameGen
                  </div>
                </div>

                <div className="bg-zinc-900/70 border border-zinc-800 rounded-lg p-4">
                  <div className="flex items-center gap-2 text-zinc-400 text-xs mb-1">
                    <Cpu className="w-4 h-4 text-sky-400" />
                    CPU / GPU Frame Cost
                  </div>
                  <div className="text-2xl font-bold font-mono text-white">
                    {perfMetrics.cpuMs} / {perfMetrics.gpuMs} ms
                  </div>
                  <div className="text-xs text-zinc-400 mt-1">
                    Thin Lists:{' '}
                    {settings['VICTORY_THIN'] === '1' ? 'Active' : 'Off'} ·
                    Relay Stage {settings['VICTORY_RELAY']}
                  </div>
                </div>

                <div className="bg-zinc-900/70 border border-zinc-800 rounded-lg p-4">
                  <div className="flex items-center gap-2 text-zinc-400 text-xs mb-1">
                    <HardDrive className="w-4 h-4 text-purple-400" />
                    Unified Memory Split
                  </div>
                  <div className="text-2xl font-bold font-mono text-white">
                    {perfMetrics.vramGb} GB VRAM
                  </div>
                  <div className="text-xs text-zinc-400 mt-1">
                    {perfMetrics.ramGb} GB Host RAM (Soft Views:{' '}
                    {settings['VICTORY_SOFT_VIEWS'] ? 'On' : 'Off'})
                  </div>
                </div>
              </div>

              <div className="bg-zinc-900/70 border border-zinc-800 rounded-lg p-5 space-y-4">
                <h3 className="text-sm font-semibold text-white flex items-center gap-2">
                  <Sparkles className="w-4 h-4 text-emerald-400" />
                  VIctory-NVIDIA Host Present &amp; Submission Pipeline
                  (crates/victory-gpu/src/host.rs)
                </h3>
                <div className="space-y-3 text-xs text-zinc-300 font-mono">
                  <div className="p-3 rounded bg-zinc-950 border border-zinc-800">
                    <div className="text-emerald-400 font-semibold mb-1">
                      1. Console Command List Recording (list.rs / list/thin.rs)
                    </div>
                    <p className="text-zinc-400 font-sans">
                      Title writes D3D12.X commands against repr(C) function
                      tables with zeroed inline fields (so every inline fast-path
                      falls through to our Rust implementations). With{' '}
                      <code>VICTORY_THIN=1</code>, calls record into compact
                      thread-local arenas and replay in parallel across{' '}
                      <code>victory-list-{'{i}'}</code> worker threads.
                    </p>
                  </div>
                  <div className="p-3 rounded bg-zinc-950 border border-zinc-800">
                    <div className="text-emerald-400 font-semibold mb-1">
                      2. Streamline DLSS Super Resolution &amp; Frame Generation
                      (streamline.rs)
                    </div>
                    <p className="text-zinc-400 font-sans">
                      Intercepts the title&apos;s FidelityFX upscaler dispatch,
                      extracts motion vectors, jitter, and depth, and evaluates{' '}
                      <code>sl.dlss</code> (Preset K/J/M/L). At{' '}
                      <code>present_planes</code>, dispatches DLSS-G or AMD FSR
                      3 frame interpolation before drawing the F3 panel and F1
                      menu onto the swap-chain back buffer.
                    </p>
                  </div>
                </div>
              </div>
            </div>
          </div>
        )}

        {/* TAB 3: RDNA2 (GFX10) -> SM 6.6 DXIL SHADER TRANSLATOR */}
        {activeTab === 'shader-translator' && (
          <div className="space-y-6">
            <div className="flex flex-col md:flex-row md:items-center justify-between gap-4 bg-zinc-900/70 border border-zinc-800 rounded-lg p-4">
              <div>
                <h2 className="text-sm font-semibold text-white">
                  crates/victory-shader Pipeline: GFX10 ISA → SSA IR →
                  Structuriser (EXEC Removal) → SM 6.6 DXIL
                </h2>
                <p className="text-xs text-zinc-400 mt-0.5">
                  Inspect how Xbox Series X|S RDNA2 shader binaries are lowered
                  to Direct3D 12 Shader Model 6.6{' '}
                  <code>ResourceDescriptorHeap[]</code> and{' '}
                  <code>SamplerDescriptorHeap[]</code>.
                </p>
              </div>
              <div className="flex flex-wrap items-center gap-2">
                {SHADER_SAMPLES.map((sample) => (
                  <button
                    key={sample.hash}
                    onClick={() => {
                      setSelectedShaderHash(sample.hash);
                      setIsCustomMode(false);
                    }}
                    className={`px-3 py-1.5 rounded text-xs font-mono cursor-pointer transition-colors ${
                      !isCustomMode && selectedShaderHash === sample.hash
                        ? 'bg-emerald-500/20 text-emerald-300 border border-emerald-500/40'
                        : 'bg-zinc-800 text-zinc-300 hover:bg-zinc-700'
                    }`}
                  >
                    {sample.name.split(' ')[0]} ({sample.hash.slice(0, 8)})
                  </button>
                ))}
                <button
                  onClick={() => {
                    setIsCustomMode(true);
                    if (!customGfx10) {
                      setCustomGfx10(selectedShader.gfx10Asm.join('\n'));
                    }
                  }}
                  className={`px-3 py-1.5 rounded text-xs font-mono cursor-pointer transition-colors ${
                    isCustomMode
                      ? 'bg-emerald-500/20 text-emerald-300 border border-emerald-500/40'
                      : 'bg-zinc-800 text-zinc-300 hover:bg-zinc-700'
                  }`}
                >
                  Custom GFX10 Probe
                </button>
              </div>
            </div>

            {/* Metadata Banner */}
            <div className="grid grid-cols-2 sm:grid-cols-5 gap-3 text-xs font-mono">
              <div className="bg-zinc-900 border border-zinc-800 rounded p-3">
                <span className="text-zinc-500 block">BLAKE3 HASH PREFIX</span>
                <span className="text-emerald-400 font-semibold">
                  {selectedShader.hash}
                </span>
              </div>
              <div className="bg-zinc-900 border border-zinc-800 rounded p-3">
                <span className="text-zinc-500 block">TARGET STAGE</span>
                <span className="text-white font-semibold">
                  {selectedShader.stage}
                </span>
              </div>
              <div className="bg-zinc-900 border border-zinc-800 rounded p-3">
                <span className="text-zinc-500 block">CONSOLE / HOST WAVE</span>
                <span className="text-white font-semibold">
                  Wave{selectedShader.waveSize} → Host Wave32
                </span>
              </div>
              <div className="bg-zinc-900 border border-zinc-800 rounded p-3">
                <span className="text-zinc-500 block">USER DATA (b0)</span>
                <span className="text-white font-semibold">
                  {selectedShader.rootUserDataDwords} dwords
                </span>
              </div>
              <div className="bg-zinc-900 border border-zinc-800 rounded p-3">
                <span className="text-zinc-500 block">PIPELINE STATUS</span>
                <span className="text-amber-300 font-semibold uppercase">
                  {selectedShader.status}
                </span>
              </div>
            </div>

            <div className="bg-zinc-900/50 border border-zinc-800 rounded-lg p-3 text-xs text-zinc-300">
              <strong className="text-emerald-400 font-mono">
                Translator Note:{' '}
              </strong>
              {selectedShader.notes}
            </div>

            {/* 4-Stage Compiler Pass View */}
            <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
              {/* Stage 1: GFX10 Disassembly */}
              <div className="bg-zinc-900/80 border border-zinc-800 rounded-lg p-4 flex flex-col">
                <div className="flex items-center justify-between mb-2">
                  <span className="text-xs font-mono font-semibold text-emerald-400">
                    1. gfx10::decode (RDNA2 Native ISA)
                  </span>
                  <span className="text-[11px] font-mono text-zinc-500">
                    crates/victory-shader/src/gfx10/mod.rs
                  </span>
                </div>
                {isCustomMode ? (
                  <textarea
                    value={customGfx10}
                    onChange={(e) => setCustomGfx10(e.target.value)}
                    rows={12}
                    className="w-full bg-zinc-950 border border-zinc-800 rounded p-3 text-xs font-mono text-zinc-200 focus:outline-none focus:border-emerald-500"
                  />
                ) : (
                  <pre className="bg-zinc-950 border border-zinc-800 rounded p-3 text-xs font-mono text-zinc-200 overflow-x-auto flex-1">
                    {selectedShader.gfx10Asm.join('\n')}
                  </pre>
                )}
              </div>

              {/* Stage 2: SSA IR */}
              <div className="bg-zinc-900/80 border border-zinc-800 rounded-lg p-4 flex flex-col">
                <div className="flex items-center justify-between mb-2">
                  <span className="text-xs font-mono font-semibold text-sky-400">
                    2. ir::build (SSA &amp; EXEC Mask Tracking)
                  </span>
                  <span className="text-[11px] font-mono text-zinc-500">
                    crates/victory-shader/src/ir.rs
                  </span>
                </div>
                <pre className="bg-zinc-950 border border-zinc-800 rounded p-3 text-xs font-mono text-zinc-200 overflow-x-auto flex-1">
                  {selectedShader.ssaIr.join('\n')}
                </pre>
              </div>

              {/* Stage 3: Structurised & Resource-Tracked IR */}
              <div className="bg-zinc-900/80 border border-zinc-800 rounded-lg p-4 flex flex-col">
                <div className="flex items-center justify-between mb-2">
                  <span className="text-xs font-mono font-semibold text-purple-400">
                    3. structure + resource::track (EXEC Removed &amp; Heap
                    Tracing)
                  </span>
                  <span className="text-[11px] font-mono text-zinc-500">
                    crates/victory-shader/src/structure.rs
                  </span>
                </div>
                <pre className="bg-zinc-950 border border-zinc-800 rounded p-3 text-xs font-mono text-zinc-200 overflow-x-auto flex-1">
                  {selectedShader.structuredIr.join('\n')}
                </pre>
              </div>

              {/* Stage 4: LLVM 3.7 DXIL Bitcode Emission */}
              <div className="bg-zinc-900/80 border border-zinc-800 rounded-lg p-4 flex flex-col">
                <div className="flex items-center justify-between mb-2">
                  <span className="text-xs font-mono font-semibold text-amber-400">
                    4. emit::lower → SM 6.6 DXIL Container
                  </span>
                  <span className="text-[11px] font-mono text-zinc-500">
                    crates/victory-shader/src/emit/lower.rs
                  </span>
                </div>
                <pre className="bg-zinc-950 border border-zinc-800 rounded p-3 text-xs font-mono text-emerald-300 overflow-x-auto flex-1">
                  {selectedShader.dxilBitcode.join('\n')}
                </pre>
              </div>
            </div>
          </div>
        )}

        {/* TAB 4: HLE IMPORT CENSUS & LOADER RESOLUTION */}
        {activeTab === 'hle-census' && (
          <div className="space-y-6">
            <div className="flex flex-col md:flex-row md:items-center justify-between gap-4 bg-zinc-900/70 border border-zinc-800 rounded-lg p-4">
              <div>
                <h2 className="text-sm font-semibold text-white flex items-center gap-2">
                  <ShieldCheck className="w-4 h-4 text-emerald-400" />
                  victory census — Console PE32+ Import Resolution Order
                </h2>
                <p className="text-xs text-zinc-400 mt-0.5">
                  1. <code>victory-hle</code> registry always wins → 2. Host
                  Windows DLL if <code>HostPolicy</code> allows → 3. Shipped
                  Title DLL → 4. Generated Stub (trap/zero).
                </p>
              </div>

              <div className="flex items-center gap-3">
                <input
                  type="text"
                  value={hleSearch}
                  onChange={(e) => setHleSearch(e.target.value)}
                  placeholder="Filter DLL or export (e.g. D3D12, XGameSave)..."
                  className="bg-zinc-950 border border-zinc-800 rounded px-3 py-1.5 text-xs font-mono text-zinc-200 w-64 focus:outline-none focus:border-emerald-500"
                />
                <label className="flex items-center gap-2 text-xs font-mono text-zinc-300 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={strictMode}
                    onChange={(e) => setStrictMode(e.target.checked)}
                    className="rounded border-zinc-700"
                  />
                  --strict (No HostPolicy pass-through)
                </label>
              </div>
            </div>

            <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-4">
              {HLE_MODULES.filter((m) => {
                if (!hleSearch.trim()) return true;
                const q = hleSearch.toLowerCase();
                return (
                  m.dllPattern.toLowerCase().includes(q) ||
                  m.crateModule.toLowerCase().includes(q) ||
                  m.keyExports.some((e) => e.toLowerCase().includes(q))
                );
              }).map((mod) => {
                const isStrictUnresolved =
                  strictMode && mod.resolution === 'HostPolicy (Win32)';
                return (
                  <div
                    key={mod.dllPattern}
                    className="bg-zinc-900/70 border border-zinc-800 rounded-lg p-4 flex flex-col justify-between gap-3"
                  >
                    <div>
                      <div className="flex items-start justify-between gap-2">
                        <span className="font-mono text-xs font-bold text-white">
                          {mod.dllPattern}
                        </span>
                        <span
                          className={`text-[10px] font-mono px-2 py-0.5 rounded border ${
                            isStrictUnresolved
                              ? 'bg-rose-500/15 text-rose-300 border-rose-500/30'
                              : mod.resolution === 'victory-hle'
                                ? 'bg-emerald-500/15 text-emerald-300 border-emerald-500/30'
                                : mod.resolution === 'HostPolicy (Win32)'
                                  ? 'bg-sky-500/15 text-sky-300 border-sky-500/30'
                                  : 'bg-purple-500/15 text-purple-300 border-purple-500/30'
                          }`}
                        >
                          {isStrictUnresolved
                            ? 'BLOCKED (--strict)'
                            : mod.resolution}
                        </span>
                      </div>
                      <div className="text-[11px] font-mono text-zinc-500 mt-0.5">
                        {mod.crateModule}
                      </div>
                      <p className="text-xs text-zinc-400 mt-2">
                        {mod.description}
                      </p>
                    </div>

                    <div className="pt-2 border-t border-zinc-800/80">
                      <div className="flex items-center justify-between text-[11px] font-mono text-zinc-400 mb-1.5">
                        <span>Key Bound Exports</span>
                        <span className="text-emerald-400">
                          {isStrictUnresolved ? 0 : mod.implementedCount}/
                          {mod.totalImports} covered
                        </span>
                      </div>
                      <div className="flex flex-wrap gap-1">
                        {mod.keyExports.map((exp) => (
                          <span
                            key={exp}
                            className="text-[11px] font-mono px-1.5 py-0.5 rounded bg-zinc-950 border border-zinc-800 text-zinc-300"
                          >
                            {exp}
                          </span>
                        ))}
                      </div>
                    </div>
                  </div>
                );
              })}
            </div>
          </div>
        )}
      </main>
    </div>
  );
}
