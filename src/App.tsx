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
  ShieldCheck,
  Sparkles,
  Gauge,
  HardDrive,
  AlertTriangle,
  Zap,
  Play,
} from 'lucide-react';
import {
  MENU_ITEMS,
  SHADER_SAMPLES,
  HLE_MODULES,
} from './data/victoryData';

type TabId =
  | 'f1-menu'
  | 'f2-advisor'
  | 'f3-panel'
  | 'shader-translator'
  | 'hle-census';

type AdvisorScenario =
  | 'live'
  | 'compiling'
  | 'gpu-busy'
  | 'cpu-wait'
  | 'vram-full'
  | 'capped';

const F1_ACTIONS: { label: string; note: string; about: [string, string, string] }[] = [
  {
    label: 'SAVE AND RESTART NOW',
    note: 'SAVED. RESTARTING LAUNCHER IN 3 SECONDS...',
    about: [
      'SAVES EVERY SETTING CHANGED ABOVE AND STARTS THE GAME',
      'AGAIN AT ONCE WITH THE NEW SETTINGS APPLIED.',
      'CLOSES THIS RUN AND OPENS A NEW LAUNCHER WINDOW.',
    ],
  },
  {
    label: 'SAVE FOR NEXT START',
    note: 'SAVED. APPLIES AT THE NEXT START',
    about: [
      'WRITES EVERY SETTING TO VICTORY-SETTINGS.TXT NOW.',
      'SETTINGS MARKED LIVE ALREADY APPLY; THE OTHERS TAKE',
      'EFFECT THE NEXT TIME YOU START THE GAME.',
    ],
  },
  {
    label: 'PRELOAD SHADERS (RESTARTS THE GAME)',
    note: 'ENTER AGAIN: SAVE, CLOSE THE GAME AND PRELOAD',
    about: [
      'MAKES EVERY SHADER AHEAD, THEN STARTS THE GAME AGAIN.',
      'TAKES A WHILE: MAYBE A LONG TIME, DEPENDING ON HARDWARE.',
      'A LATER UPDATE OF THIS BUILD MAY NEED A NEW PRELOAD.',
    ],
  },
  {
    label: 'CLEAR SHADER CACHE (RESTARTS THE GAME)',
    note: 'ENTER AGAIN: SAVE, CLOSE THE GAME AND CLEAR SHADERS',
    about: [
      'DELETES THE SHADERS AND PIPELINES MADE SO FAR AND RESTARTS.',
      'THE FIRST START AFTER IT MAY MISS PARTS OF THE PICTURE:',
      'START ONCE MORE, OR PRELOAD SHADERS. SAVES ARE KEPT.',
    ],
  },
  {
    label: 'RESET TO PLAY DEFAULTS',
    note: 'RESET. PLAY DEFAULTS AT THE NEXT START',
    about: [
      'REMOVES VICTORY-SETTINGS.TXT SO THE NEXT START USES THE',
      'PLAY DEFAULTS AGAIN.',
      'YOUR GAME SAVES ARE KEPT.',
    ],
  },
  {
    label: 'EXPORT SAVE TO SAVES',
    note: 'EXPORTED TO SAVES: SAVE-2026-11-29.ZIP',
    about: [
      'MAKES A ZIP OF YOUR SAVE IN SAVES, IN THE FOLDER OF',
      'GAME_SCARLETT_MASTER.EXE. SEND THAT ZIP TO SHARE IT.',
      'YOUR SAVE STAYS AS IT IS. GAME SETTINGS ARE LEFT OUT.',
    ],
  },
  {
    label: 'IMPORT SAVE FROM SAVES',
    note: '3 IN SAVES — PICK A SAVE ZIP AND PRESS ENTER TWICE',
    about: [
      'PUT A SAVE ZIP INTO SAVES, IN THE FOLDER OF',
      'GAME_SCARLETT_MASTER.EXE, THEN PRESS ENTER HERE AND',
      'PICK IT FROM THE LIST. YOUR GAME SETTINGS ARE KEPT.',
    ],
  },
  {
    label: 'CLOSE',
    note: 'SAVED. ON NOW',
    about: [
      'CLOSES THIS SETTINGS MENU AND RETURNS KEYBOARD FOCUS',
      'TO THE GAME. PRESS F1 AT ANY TIME TO OPEN IT AGAIN.',
      'L3 + R3 ON CONTROLLER ALSO OPENS IT WHEN PAD SHORTCUT IS ON.',
    ],
  },
];

export default function App() {
  const [activeTab, setActiveTab] = useState<TabId>('f1-menu');

  // Default values at start (to track `*` changed markers like menu.rs `started`)
  const defaultSettings = useMemo(() => {
    const initial: Record<string, string> = {};
    for (const item of MENU_ITEMS) {
      initial[item.varName] = item.values[0]?.value ?? '';
    }
    return initial;
  }, []);

  const [settings, setSettings] = useState<Record<string, string>>(defaultSettings);
  const [startedSettings, setStartedSettings] =
    useState<Record<string, string>>(defaultSettings);
  const [menuNote, setMenuNote] = useState<string>('');
  const [selectedIndex, setSelectedIndex] = useState<number>(0);
  const [categoryFilter, setCategoryFilter] = useState<string>('all');
  const [copiedConfig, setCopiedConfig] = useState<boolean>(false);
  const [copiedCmd, setCopiedCmd] = useState<boolean>(false);
  const [copiedPs, setCopiedPs] = useState<boolean>(false);

  // F2 Advisor scenario state
  const [advisorScenario, setAdvisorScenario] =
    useState<AdvisorScenario>('live');
  const [showFirstStartBanner, setShowFirstStartBanner] =
    useState<boolean>(true);

  // F3 Panel flush status
  const [flushNotice, setFlushNotice] = useState<string>('');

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

  const totalRows =
    categoryFilter === 'all'
      ? visibleMenuItems.length + F1_ACTIONS.length
      : visibleMenuItems.length;

  const safeIndex = Math.min(selectedIndex, Math.max(0, totalRows - 1));
  const isActionSelected =
    categoryFilter === 'all' && safeIndex >= visibleMenuItems.length;
  const activeItem = !isActionSelected ? visibleMenuItems[safeIndex] : null;
  const activeAction = isActionSelected
    ? F1_ACTIONS[safeIndex - visibleMenuItems.length]
    : null;

  const cycleSetting = (varName: string, dir: 1 | -1) => {
    const spec = MENU_ITEMS.find((i) => i.varName === varName);
    if (!spec) return;
    const currentVal = settings[varName] ?? spec.values[0].value;
    const idx = spec.values.findIndex((v) => v.value === currentVal);
    const nextIdx = (idx + dir + spec.values.length) % spec.values.length;
    const nextVal = spec.values[nextIdx].value;

    setSettings((prev) => {
      const next = { ...prev, [varName]: nextVal };
      // Series S scene resolution & DLSS coupling from menu.rs `match_series_s`
      if (next['VICTORY_MENU_CONSOLE'] === 'series-s') {
        const sMap: Record<string, string> = {
          quality: '720',
          balanced: '626',
          performance: '540',
          ultraperformance: '360',
        };
        const revMap: Record<string, string> = {
          '720': 'quality',
          '626': 'balanced',
          '540': 'performance',
          '360': 'ultraperformance',
        };
        if (varName === 'VICTORY_MENU_DLSS' && sMap[nextVal]) {
          next['VICTORY_MENU_S_RES'] = sMap[nextVal];
        } else if (varName === 'VICTORY_MENU_S_RES' && revMap[nextVal]) {
          next['VICTORY_MENU_DLSS'] = revMap[nextVal];
        }
      }
      return next;
    });

    setMenuNote(
      spec.live ? 'SAVED. ON NOW' : 'SAVED. APPLIES AT THE NEXT START'
    );
  };

  const resetDefaults = () => {
    setSettings(defaultSettings);
    setStartedSettings(defaultSettings);
    setMenuNote('RESET. PLAY DEFAULTS AT THE NEXT START');
  };

  const triggerAction = (actionIndex: number) => {
    const action = F1_ACTIONS[actionIndex];
    if (!action) return;
    if (action.label === 'RESET TO PLAY DEFAULTS') {
      resetDefaults();
      return;
    }
    if (
      action.label === 'SAVE AND RESTART NOW' ||
      action.label === 'SAVE FOR NEXT START'
    ) {
      setStartedSettings({ ...settings });
    }
    setMenuNote(action.note);
  };

  // Keyboard navigation for F1, F2, F3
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
      } else if (e.key === 'F2') {
        e.preventDefault();
        setActiveTab('f2-advisor');
      } else if (e.key === 'F3') {
        e.preventDefault();
        setActiveTab('f3-panel');
      } else if (e.key === 'F7' && activeTab === 'f3-panel') {
        e.preventDefault();
        setFlushNotice('F7 HARD FLUSH: EVICTED NON-PINNED HEAPS & DESCRIPTORS');
        setTimeout(() => setFlushNotice(''), 3000);
      } else if (e.key === 'F8' && activeTab === 'f3-panel') {
        e.preventDefault();
        setFlushNotice('F8 SOFT FLUSH: RECYCLED RETIRING LISTS & STAGING RING');
        setTimeout(() => setFlushNotice(''), 3000);
      } else if (activeTab === 'f1-menu') {
        if (e.key === 'ArrowDown') {
          e.preventDefault();
          setSelectedIndex((prev) => Math.min(prev + 1, totalRows - 1));
        } else if (e.key === 'ArrowUp') {
          e.preventDefault();
          setSelectedIndex((prev) => Math.max(prev - 1, 0));
        } else if (e.key === 'ArrowRight' && activeItem) {
          e.preventDefault();
          cycleSetting(activeItem.varName, 1);
        } else if (e.key === 'ArrowLeft' && activeItem) {
          e.preventDefault();
          cycleSetting(activeItem.varName, -1);
        } else if (e.key === 'Enter') {
          e.preventDefault();
          if (isActionSelected) {
            triggerAction(safeIndex - visibleMenuItems.length);
          } else if (activeItem) {
            cycleSetting(activeItem.varName, 1);
          }
        }
      }
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  });

  // Derived performance metrics based on current F1 settings (matching README & panel.rs)
  const perfMetrics = useMemo(() => {
    const isSeriesS = settings['VICTORY_MENU_CONSOLE'] === 'series-s';
    const dlss = settings['VICTORY_MENU_DLSS'] || 'quality';
    const fgMult = Number(settings['VICTORY_MENU_FRAMEGEN'] || '2');
    const rayTracing = settings['VICTORY_BVH_BUILDER'] === '1';
    const leaveOut =
      settings['VICTORY_LEAVE_OUT'] === '02384a60fda6f2d0,731a39171b568298';
    const thinLists = settings['VICTORY_THIN'] === '1';
    const relayStage = Number(settings['VICTORY_RELAY'] || '2');
    const fpsCap = Number(settings['VICTORY_MENU_FPS'] || '1000');

    let cpuMs = 20.8;
    if (!thinLists) cpuMs += 4.2;
    if (relayStage === 0) cpuMs += 7.5;
    if (isSeriesS) cpuMs -= 2.6;

    let gpuMs = isSeriesS ? 16.4 : 21.6;
    if (dlss === 'balanced') gpuMs *= 0.91;
    else if (dlss === 'performance') gpuMs *= 0.82;
    else if (dlss === 'ultraperformance') gpuMs *= 0.71;
    else if (dlss === 'dlaa' || dlss === 'off') gpuMs *= 1.32;

    if (!leaveOut) gpuMs += 5.6;
    if (rayTracing) {
      gpuMs = 285.0;
      cpuMs = 95.0;
    }

    let frameMs = Math.max(cpuMs, gpuMs);
    let nativeFps = 1000 / frameMs;
    const effectiveMult = fgMult > 0 ? fgMult : 1;
    let presentedFps = nativeFps * effectiveMult;

    if (fpsCap < 1000 && presentedFps > fpsCap) {
      presentedFps = fpsCap;
      nativeFps = fpsCap / effectiveMult;
      frameMs = 1000 / nativeFps;
    }

    const vramGb = isSeriesS ? 5.8 : rayTracing ? 11.6 : 8.1;
    const budgetGb = 12.0;
    const ramGb = isSeriesS ? 14.2 : 17.8;

    const sceneRes = isSeriesS
      ? `${Math.round((Number(settings['VICTORY_MENU_S_RES'] || '720') * 16) / 9)}X${settings['VICTORY_MENU_S_RES'] || '720'}`
      : dlss === 'quality'
        ? '1707X960'
        : dlss === 'balanced'
          ? '1485X835'
          : dlss === 'performance'
            ? '1280X720'
            : dlss === 'ultraperformance'
              ? '854X480'
              : '2560X1440';
    const outRes = isSeriesS
      ? '1920X1080'
      : settings['VICTORY_MENU_RES'] === '2160'
        ? '3840X2160'
        : settings['VICTORY_MENU_RES'] === '1080'
          ? '1920X1080'
          : '2560X1440';

    return {
      cpuMs: cpuMs.toFixed(1),
      gpuMs: gpuMs.toFixed(1),
      waitMs: Math.max(0.1, gpuMs - cpuMs + 1.2).toFixed(1),
      longestMs: Math.round(frameMs * 1.35),
      frameMs: frameMs.toFixed(1),
      nativeFps: nativeFps.toFixed(1),
      presentedFps: presentedFps.toFixed(1),
      effectiveMult,
      vramGb: vramGb.toFixed(1),
      budgetGb: budgetGb.toFixed(1),
      ramGb: ramGb.toFixed(1),
      sceneRes,
      outRes,
      isSeriesS,
      dlss,
      rayTracing,
      fpsCap,
    };
  }, [settings]);

  // Authentic F2 `advice(&Sample)` generator matching crates/victory-gpu/src/host/panel.rs
  const f2AdviceLines = useMemo(() => {
    const fps = Number(perfMetrics.nativeFps);
    const ms = Number(perfMetrics.frameMs);
    let gpuMs = Number(perfMetrics.gpuMs);
    let making = 0;
    let dropped = 0;
    let vram = Number(perfMetrics.vramGb);
    const budget = Number(perfMetrics.budgetGb);
    let capped =
      perfMetrics.fpsCap < 1000 &&
      Number(perfMetrics.presentedFps) >= perfMetrics.fpsCap * 0.95;

    if (advisorScenario === 'compiling') {
      making = 14;
      dropped = 38;
    } else if (advisorScenario === 'gpu-busy') {
      gpuMs = ms * 0.94;
      capped = false;
    } else if (advisorScenario === 'cpu-wait') {
      gpuMs = ms * 0.58;
      capped = false;
    } else if (advisorScenario === 'vram-full') {
      vram = 11.8;
    } else if (advisorScenario === 'capped') {
      capped = true;
    }

    const out: string[] = [
      `${Math.round(fps)} FPS  (${ms.toFixed(1)} MS PER FRAME)`,
    ];
    const add = (what: string, help: string) => {
      if (out.length + 2 <= 7) {
        out.push(what);
        out.push(`  TRY: ${help}`);
      }
    };

    const gpu = gpuMs >= ms * 0.85;
    const gpuHelp = perfMetrics.rayTracing
      ? 'TURN OFF RAY TRACING IN F1, OR PICK A LOWER DLSS MODE'
      : perfMetrics.dlss === 'quality' ||
          perfMetrics.dlss === 'dlaa' ||
          perfMetrics.dlss === 'off'
        ? 'SET DLSS TO BALANCED OR PERFORMANCE IN F1'
        : perfMetrics.effectiveMult < 2
          ? 'TURN ON FRAME GENERATION IN F1'
          : 'PICK A LOWER DLSS MODE OR A SMALLER RESOLUTION';

    const gpuLine = (lead: string) =>
      `${lead}: YOUR GPU IS FULLY BUSY (${Math.round(gpuMs)} OF EVERY ${Math.round(ms)} MS)`;

    if (making > 0) {
      add(
        `LIMIT: ${making} SHADERS STILL COMPILING (STUTTER, MISSING OBJECTS)`,
        'WAIT, IT CLEARS BY ITSELF. RUN THE PRELOAD BEFORE PLAYING'
      );
      if (gpu) {
        add(gpuLine('ALSO'), gpuHelp);
      }
    } else if (capped) {
      const capShown =
        perfMetrics.fpsCap < 1000 ? perfMetrics.fpsCap : 60;
      add(
        `LIMIT: THE FRAME RATE CAP (${capShown} FPS)`,
        'RAISE FRAME RATE CAP IN F1'
      );
    } else if (gpu) {
      add(gpuLine('LIMIT'), gpuHelp);
    } else {
      const help =
        perfMetrics.effectiveMult < 2
          ? 'TURN ON FRAME GENERATION IN F1. LOWER GRAPHICS WILL NOT HELP'
          : 'CLOSE BACKGROUND APPS. LOWER GRAPHICS WILL NOT HELP';
      const idle = Math.max(0, ms - gpuMs);
      add(
        `LIMIT: YOUR CPU (THE GPU WAITS ${Math.round(idle)} OF EVERY ${Math.round(ms)} MS)`,
        help
      );
    }

    if (budget > 0 && vram >= budget * 0.97) {
      add(
        `ALSO: VIDEO MEMORY IS FULL (${vram.toFixed(1)} OF ${budget.toFixed(1)} GB)`,
        'A LOWER DLSS MODE, OR CLOSE APPS THAT USE THE GPU'
      );
    }
    if (making === 0 && dropped >= 1) {
      add(
        `NOTE: ${dropped} DRAWS SKIPPED, THEIR SHADERS CANNOT BE CONVERTED YET`,
        'NOTHING ON YOUR SIDE. A LATER BUILD FIXES THESE'
      );
    }
    if (showFirstStartBanner) {
      out.push(
        'SHOWN FOR 1 MINUTE ON THE FIRST START OF A NEW BUILD, TO SAY WHAT'
      );
      out.push(
        'THE GAME IS DOING. KEEP IT ON: F2, OR F1 > WHAT LIMITS FPS (F2)'
      );
    }
    return out;
  }, [perfMetrics, advisorScenario, showFirstStartBanner]);

  // Formatted victory-settings.txt output
  const settingsFileContent = useMemo(() => {
    const lines = [
      '# Saved by the F1 menu; applied over the play settings at every start (an empty value: unset).',
    ];
    for (const item of MENU_ITEMS) {
      const val = settings[item.varName] ?? '';
      lines.push(`${item.varName}=${val}`);
    }
    return lines.join('\n');
  }, [settings]);

  const powershellBuildAndRun = useMemo(() => {
    return [
      'git clone https://github.com/trustno1-coder/VIctory-NVIDIA-gpu-work.git',
      'cd VIctory-NVIDIA-gpu-work',
      'cargo build --release --locked -p victory',
      '.\\Get-D3D12.cmd',
      '.\\Get-NVIDIA-DLSS.cmd',
      "powershell -ExecutionPolicy Bypass -File scripts\\play-foxhound.ps1 -Exe 'F:\\game\\Game\\game_scarlett_master.exe'",
    ].join('\n');
  }, []);

  const cliCommand = useMemo(() => {
    const consoleArg = settings['VICTORY_MENU_CONSOLE'] || 'series-x';
    const dlss = settings['VICTORY_MENU_DLSS'] || 'quality';
    const fg = settings['VICTORY_MENU_FRAMEGEN'] || '2';
    const fps = settings['VICTORY_MENU_FPS'] || '1000';
    return `.\\victory.exe play "F:\\game\\Game\\game_scarlett_master.exe" --console ${consoleArg} --set VICTORY_MENU_DLSS=${dlss} --set VICTORY_MENU_FRAMEGEN=${fg} --set VICTORY_MENU_FPS=${fps}`;
  }, [settings]);

  const selectedShader =
    SHADER_SAMPLES.find((s) => s.hash === selectedShaderHash) ||
    SHADER_SAMPLES[0];

  const copyToClipboard = (text: string, type: 'config' | 'cmd' | 'ps') => {
    navigator.clipboard.writeText(text);
    if (type === 'config') {
      setCopiedConfig(true);
      setTimeout(() => setCopiedConfig(false), 2000);
    } else if (type === 'cmd') {
      setCopiedCmd(true);
      setTimeout(() => setCopiedCmd(false), 2000);
    } else {
      setCopiedPs(true);
      setTimeout(() => setCopiedPs(false), 2000);
    }
  };

  return (
    <div className="min-h-screen bg-[#06090E] text-zinc-100 flex flex-col font-sans">
      {/* Top In-Game HUD Status Strip (Simulating Compact Top-Left FPS Badge + F2 Headline) */}
      <div className="bg-[#0A0E16] border-b border-emerald-500/30 px-4 py-2 text-xs font-mono flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-3">
          {/* Authentic Compact FPS Badge from menu.rs when F1 is closed */}
          <div className="inline-flex items-center gap-2 px-2.5 py-1 bg-[#0E221A] border-l-2 border-b border-r border-t border-emerald-400/80 shadow-[0_0_15px_rgba(52,235,152,0.15)]">
            <span className="w-1.5 h-1.5 bg-emerald-400 animate-pulse" />
            <span className="text-[#34EB98] font-bold tracking-wider">
              {perfMetrics.nativeFps} FPS
            </span>
            {perfMetrics.effectiveMult > 1 && (
              <span className="text-[#38C6F8] font-bold tracking-wider">
                {perfMetrics.presentedFps} SHOWN ({perfMetrics.effectiveMult}X)
              </span>
            )}
          </div>
          <span className="text-zinc-400 hidden sm:inline">
            VIctory-NVIDIA-gpu-work · Build 1.0.2.1 · Memory Guard Elastic Commit
            Active
          </span>
        </div>

        <div className="flex items-center gap-2">
          <span className="text-amber-300/95 truncate max-w-xl">
            {f2AdviceLines[1] || f2AdviceLines[0]}
          </span>
          <div className="hidden md:flex items-center gap-1 text-[11px] text-zinc-400 border-l border-zinc-800 pl-2">
            <kbd className="px-1.5 py-0.5 bg-zinc-900 border border-zinc-700 text-emerald-300">
              F1
            </kbd>
            <kbd className="px-1.5 py-0.5 bg-zinc-900 border border-zinc-700 text-amber-300">
              F2
            </kbd>
            <kbd className="px-1.5 py-0.5 bg-zinc-900 border border-zinc-700 text-sky-300">
              F3
            </kbd>
          </div>
        </div>
      </div>

      {/* Main Header */}
      <header className="border-b border-zinc-800/80 bg-[#080C12]/90 backdrop-blur sticky top-0 z-20">
        <div className="max-w-7xl mx-auto px-4 sm:px-6 py-3.5 flex flex-col lg:flex-row lg:items-center lg:justify-between gap-4">
          <div>
            <div className="flex items-center gap-2.5">
              <Terminal className="w-5 h-5 text-[#34EB98]" />
              <h1 className="text-lg sm:text-xl font-bold tracking-tight text-white">
                VIctory-NVIDIA-gpu-work Runtime &amp; HUD Workbench
              </h1>
            </div>
            <p className="text-xs text-zinc-400 mt-0.5">
              Native Xbox Series X|S x86-64 Compatibility Layer · D3D12.X → Host
              D3D12 + Streamline DLSS/FSR 3 · GFX10 RDNA2 → SM 6.6 DXIL
            </p>
          </div>

          {/* Navigation Tabs */}
          <nav className="flex flex-wrap gap-1.5 bg-[#0A0E16] p-1 border border-zinc-800">
            <button
              onClick={() => setActiveTab('f1-menu')}
              className={`flex items-center gap-1.5 px-3 py-1.5 text-xs font-mono font-medium transition-colors cursor-pointer ${
                activeTab === 'f1-menu'
                  ? 'bg-[#143224] text-[#34EB98] border border-[#2ED589]'
                  : 'text-zinc-400 hover:text-zinc-200 border border-transparent'
              }`}
            >
              <Sliders className="w-3.5 h-3.5" />
              F1 Settings Menu
            </button>
            <button
              onClick={() => setActiveTab('f2-advisor')}
              className={`flex items-center gap-1.5 px-3 py-1.5 text-xs font-mono font-medium transition-colors cursor-pointer ${
                activeTab === 'f2-advisor'
                  ? 'bg-amber-500/15 text-amber-300 border border-amber-400/70'
                  : 'text-zinc-400 hover:text-zinc-200 border border-transparent'
              }`}
            >
              <AlertTriangle className="w-3.5 h-3.5" />
              F2 What Limits FPS
            </button>
            <button
              onClick={() => setActiveTab('f3-panel')}
              className={`flex items-center gap-1.5 px-3 py-1.5 text-xs font-mono font-medium transition-colors cursor-pointer ${
                activeTab === 'f3-panel'
                  ? 'bg-sky-500/15 text-[#38C6F8] border border-[#38C6F8]/70'
                  : 'text-zinc-400 hover:text-zinc-200 border border-transparent'
              }`}
            >
              <Activity className="w-3.5 h-3.5" />
              F3 Telemetry Panel
            </button>
            <button
              onClick={() => setActiveTab('shader-translator')}
              className={`flex items-center gap-1.5 px-3 py-1.5 text-xs font-mono font-medium transition-colors cursor-pointer ${
                activeTab === 'shader-translator'
                  ? 'bg-[#143224] text-[#34EB98] border border-[#2ED589]'
                  : 'text-zinc-400 hover:text-zinc-200 border border-transparent'
              }`}
            >
              <Code2 className="w-3.5 h-3.5" />
              RDNA2 → DXIL
            </button>
            <button
              onClick={() => setActiveTab('hle-census')}
              className={`flex items-center gap-1.5 px-3 py-1.5 text-xs font-mono font-medium transition-colors cursor-pointer ${
                activeTab === 'hle-census'
                  ? 'bg-[#143224] text-[#34EB98] border border-[#2ED589]'
                  : 'text-zinc-400 hover:text-zinc-200 border border-transparent'
              }`}
            >
              <Layers className="w-3.5 h-3.5" />
              HLE Census
            </button>
          </nav>
        </div>
      </header>

      {/* Main Content */}
      <main className="flex-1 max-w-7xl w-full mx-auto px-4 sm:px-6 py-6">
        {/* TAB 1: F1 SETTINGS MENU & CONFIGURATOR */}
        {activeTab === 'f1-menu' && (
          <div className="grid grid-cols-1 lg:grid-cols-12 gap-6">
            {/* Left: Authentic Themed F1 In-Game Overlay Simulator (crates/victory-gpu/src/host/menu.rs) */}
            <div className="lg:col-span-7 flex flex-col gap-3">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  <span className="text-xs font-mono uppercase tracking-wider text-emerald-400">
                    F1 HUD Overlay · crates/victory-gpu/src/host/menu.rs
                  </span>
                </div>
                <div className="flex flex-wrap items-center gap-1">
                  {(
                    [
                      ['all', 'All + Actions'],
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
                      className={`px-2 py-1 text-xs font-mono cursor-pointer transition-colors ${
                        categoryFilter === cat
                          ? 'bg-[#143224] text-[#34EB98] border border-[#2ED589]/70'
                          : 'bg-[#0A0E16] text-zinc-400 hover:text-zinc-200 border border-zinc-800'
                      }`}
                    >
                      {label}
                    </button>
                  ))}
                </div>
              </div>

              {/* Upgraded Cyber-Emerald F1 HUD Overlay Box (matching font::Palette & menu.rs) */}
              <div className="relative bg-[#0A0E16] border-2 border-[#2ED589] shadow-[0_0_40px_rgba(46,213,137,0.14)] font-mono text-xs select-none overflow-hidden">
                {/* Double-thick Corner L-Brackets */}
                <div className="pointer-events-none absolute top-0 left-0 w-3.5 h-3.5 border-t-2 border-l-2 border-[#34EB98]" />
                <div className="pointer-events-none absolute top-0 right-0 w-3.5 h-3.5 border-t-2 border-r-2 border-[#34EB98]" />
                <div className="pointer-events-none absolute bottom-0 left-0 w-3.5 h-3.5 border-b-2 border-l-2 border-[#34EB98]" />
                <div className="pointer-events-none absolute bottom-0 right-0 w-3.5 h-3.5 border-b-2 border-r-2 border-[#34EB98]" />

                {/* Header Band (palette.header_bg) */}
                <div className="bg-[#0E221A] border-b-2 border-[#2ED589] px-4 py-3">
                  <div className="flex items-center justify-between font-bold tracking-wider">
                    <span className="text-[#34EB98] drop-shadow-[1px_1px_0px_#04060A]">
                      SETTINGS
                    </span>
                    <span className="text-[#38C6F8] drop-shadow-[1px_1px_0px_#04060A]">
                      F1/ESC OR L3+R3 CLOSES
                    </span>
                  </div>
                  <div className="text-[#8B9DB4] text-[11px] mt-0.5 tracking-wide">
                    UP/DOWN PICK  LEFT/RIGHT CHANGE  ENTER DOES IT
                  </div>
                </div>

                {/* Settings & Actions Rows */}
                <div className="p-2.5 space-y-0.5 max-h-[410px] overflow-y-auto">
                  {visibleMenuItems.map((item, idx) => {
                    const isSelected = idx === safeIndex;
                    const currentVal =
                      settings[item.varName] ?? item.values[0].value;
                    const startedVal =
                      startedSettings[item.varName] ?? item.values[0].value;
                    const isChanged = currentVal !== startedVal;
                    const currentLabel =
                      item.values.find((v) => v.value === currentVal)?.label ??
                      currentVal;

                    return (
                      <div
                        key={item.varName}
                        onClick={() => setSelectedIndex(idx)}
                        className={`relative flex items-center justify-between px-3 py-1.5 cursor-pointer transition-colors ${
                          isSelected
                            ? 'bg-[#143224]'
                            : 'hover:bg-[#0E1522]'
                        }`}
                      >
                        {/* Left vertical emerald bar on selected row */}
                        {isSelected && (
                          <div className="absolute left-0 top-0 bottom-0 w-1 bg-[#34EB98]" />
                        )}

                        <div className="flex items-center gap-2">
                          <span
                            className={`w-3 inline-block font-bold ${
                              isSelected ? 'text-[#34EB98]' : 'text-transparent'
                            }`}
                          >
                            ▶
                          </span>
                          <span
                            className={`tracking-wider font-semibold drop-shadow-[1px_1px_0px_#04060A] ${
                              isSelected ? 'text-[#34EB98]' : 'text-[#F4F7FA]'
                            }`}
                          >
                            {item.label}
                          </span>
                        </div>

                        <div className="flex items-center gap-1.5">
                          <button
                            onClick={(e) => {
                              e.stopPropagation();
                              setSelectedIndex(idx);
                              cycleSetting(item.varName, -1);
                            }}
                            className={`px-1 cursor-pointer font-bold ${
                              isSelected
                                ? 'text-[#34EB98]'
                                : 'text-[#8B9DB4] hover:text-white'
                            }`}
                            title="Previous value (Left Arrow)"
                          >
                            &lt;
                          </button>
                          <span
                            className={`min-w-[130px] text-center font-bold tracking-wider drop-shadow-[1px_1px_0px_#04060A] ${
                              isSelected ? 'text-[#34EB98]' : 'text-[#38C6F8]'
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
                            className={`px-1 cursor-pointer font-bold ${
                              isSelected
                                ? 'text-[#34EB98]'
                                : 'text-[#8B9DB4] hover:text-white'
                            }`}
                            title="Next value (Right Arrow)"
                          >
                            &gt;
                          </button>

                          {/* * / LIVE / *LIVE badge in amber */}
                          <span className="w-12 text-right text-[11px] font-bold text-[#FBBF24]">
                            {isChanged
                              ? item.live
                                ? '*LIVE'
                                : '*'
                              : item.live
                                ? 'LIVE'
                                : ''}
                          </span>
                        </div>
                      </div>
                    );
                  })}

                  {/* Action Rows from menu.rs ACTIONS */}
                  {categoryFilter === 'all' && (
                    <div className="pt-1.5 mt-1.5 border-t border-[#243E36]/70 space-y-0.5">
                      {F1_ACTIONS.map((action, actIdx) => {
                        const rowIdx = visibleMenuItems.length + actIdx;
                        const isSelected = rowIdx === safeIndex;
                        return (
                          <div
                            key={action.label}
                            onClick={() => {
                              setSelectedIndex(rowIdx);
                              triggerAction(actIdx);
                            }}
                            className={`relative flex items-center justify-between px-3 py-1.5 cursor-pointer transition-colors ${
                              isSelected
                                ? 'bg-[#143224]'
                                : 'hover:bg-[#0E1522]'
                            }`}
                          >
                            {isSelected && (
                              <div className="absolute left-0 top-0 bottom-0 w-1 bg-[#34EB98]" />
                            )}
                            <div className="flex items-center gap-2">
                              <span
                                className={`w-3 inline-block font-bold ${
                                  isSelected
                                    ? 'text-[#34EB98]'
                                    : 'text-transparent'
                                }`}
                              >
                                ▶
                              </span>
                              <span
                                className={`tracking-wider font-bold drop-shadow-[1px_1px_0px_#04060A] ${
                                  isSelected
                                    ? 'text-[#34EB98]'
                                    : 'text-[#F4F7FA]'
                                }`}
                              >
                                {action.label}
                              </span>
                            </div>
                            <span className="text-[10px] text-[#38C6F8]">
                              ENTER
                            </span>
                          </div>
                        );
                      })}
                    </div>
                  )}
                </div>

                {/* Recessed Bottom ABOUT & Footer Well (palette.well_bg) */}
                <div className="bg-[#0E1420] border-t-2 border-[#243E36] px-4 py-3 space-y-2">
                  {/* 3-line ABOUT box */}
                  <div className="border-l-2 border-[#243E36] pl-3 space-y-0.5 min-h-[56px]">
                    {activeItem && (
                      <>
                        <div className="text-[10px] text-[#38C6F8] font-bold">
                          ENV: {activeItem.varName}=
                          {`"${settings[activeItem.varName] ?? ''}"`}
                        </div>
                        {activeItem.about.map((line, i) => (
                          <div
                            key={i}
                            className="text-[#F4F7FA] tracking-wider drop-shadow-[1px_1px_0px_#04060A]"
                          >
                            {line || '\u00A0'}
                          </div>
                        ))}
                      </>
                    )}
                    {activeAction &&
                      activeAction.about.map((line, i) => (
                        <div
                          key={i}
                          className={`tracking-wider drop-shadow-[1px_1px_0px_#04060A] ${
                            line.startsWith('DELETES THE SHADERS')
                              ? 'text-[#FBBF24] font-bold'
                              : 'text-[#F4F7FA]'
                          }`}
                        >
                          {line}
                        </div>
                      ))}
                  </div>

                  {/* Dotted note rule + Status Note & REPO link */}
                  <div className="pt-2 border-t border-dotted border-[#243E36] space-y-1">
                    <div className="text-[11px] font-bold tracking-wider">
                      {menuNote ? (
                        <span className="text-[#FBBF24]">{menuNote}</span>
                      ) : (
                        <span>
                          <span className="text-[#FBBF24]">*</span>
                          <span className="text-[#8B9DB4]">
                            {' '}
                            = CHANGED: APPLIES AT THE NEXT START UNLESS LIVE
                          </span>
                        </span>
                      )}
                    </div>
                    <div className="flex items-center justify-between text-[11px]">
                      <span className="text-[#38C6F8] font-bold tracking-wider">
                        GITHUB.COM/TRUSTNO1-CODER/VICTORY-NVIDIA-GPU-WORK
                      </span>
                      <button
                        onClick={resetDefaults}
                        className="flex items-center gap-1 text-[#8B9DB4] hover:text-[#34EB98] cursor-pointer"
                      >
                        <RotateCcw className="w-3 h-3" />
                        RESET
                      </button>
                    </div>
                  </div>
                </div>
              </div>
            </div>

            {/* Right: Build & Launch Commands + Generated victory-settings.txt */}
            <div className="lg:col-span-5 flex flex-col gap-4">
              {/* Building it yourself & PowerShell Launcher card */}
              <div className="bg-[#0A0E16] border border-zinc-800 p-4">
                <div className="flex items-center justify-between mb-2">
                  <div>
                    <span className="text-xs font-mono font-bold uppercase tracking-wider text-[#34EB98] block">
                      Build &amp; Launch (VIctory-NVIDIA-gpu-work)
                    </span>
                    <span className="text-[11px] text-zinc-400">
                      Target: F:\game\Game\game_scarlett_master.exe
                    </span>
                  </div>
                  <button
                    onClick={() =>
                      copyToClipboard(powershellBuildAndRun, 'ps')
                    }
                    className="flex items-center gap-1 text-xs font-mono px-2.5 py-1 bg-[#143224] hover:bg-[#1b4330] text-[#34EB98] border border-[#2ED589]/50 cursor-pointer"
                  >
                    {copiedPs ? (
                      <>
                        <Check className="w-3.5 h-3.5" />
                        Copied
                      </>
                    ) : (
                      <>
                        <Copy className="w-3.5 h-3.5" />
                        Copy PowerShell
                      </>
                    )}
                  </button>
                </div>
                <pre className="bg-[#06090E] border border-zinc-800/90 p-3 text-xs font-mono text-[#38C6F8] overflow-x-auto leading-relaxed">
                  {powershellBuildAndRun}
                </pre>
              </div>

              {/* Direct victory.exe CLI Command */}
              <div className="bg-[#0A0E16] border border-zinc-800 p-4">
                <div className="flex items-center justify-between mb-2">
                  <span className="text-xs font-mono font-bold uppercase tracking-wider text-zinc-300">
                    Direct victory.exe Play Command
                  </span>
                  <button
                    onClick={() => copyToClipboard(cliCommand, 'cmd')}
                    className="flex items-center gap-1 text-xs font-mono px-2 py-1 bg-zinc-900 hover:bg-zinc-800 text-zinc-200 border border-zinc-700 cursor-pointer"
                  >
                    {copiedCmd ? (
                      <>
                        <Check className="w-3.5 h-3.5 text-[#34EB98]" />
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
                <pre className="bg-[#06090E] border border-zinc-800/90 p-3 text-xs font-mono text-[#34EB98] overflow-x-auto">
                  {cliCommand}
                </pre>
              </div>

              {/* Exported victory-settings.txt */}
              <div className="bg-[#0A0E16] border border-zinc-800 p-4 flex-1 flex flex-col">
                <div className="flex items-center justify-between mb-2">
                  <div>
                    <span className="text-xs font-mono font-bold uppercase tracking-wider text-zinc-300 block">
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
                    className="flex items-center gap-1 text-xs font-mono px-2.5 py-1 bg-[#2ED589] hover:bg-[#34EB98] text-black font-bold cursor-pointer"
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
                <pre className="bg-[#06090E] border border-zinc-800/90 p-3 text-xs font-mono text-zinc-300 overflow-y-auto max-h-[250px] flex-1">
                  {settingsFileContent}
                </pre>
              </div>
            </div>
          </div>
        )}

        {/* TAB 2: F2 PERFORMANCE ADVISOR ("WHAT LIMITS FPS") */}
        {activeTab === 'f2-advisor' && (
          <div className="space-y-6">
            <div className="flex flex-col md:flex-row md:items-center justify-between gap-4 bg-[#0A0E16] border border-zinc-800 p-4">
              <div>
                <h2 className="text-sm font-mono font-bold text-white flex items-center gap-2">
                  <AlertTriangle className="w-4 h-4 text-[#FBBF24]" />
                  F2 Performance Advisor Overlay ·
                  crates/victory-gpu/src/host/panel.rs (Advisor 68×9 Box)
                </h2>
                <p className="text-xs text-zinc-400 mt-0.5">
                  Drawn at the top-center of the swap chain. Diagnoses every
                  500 ms whether shader compilation, the FPS cap, GPU busy time,
                  CPU recording wait, or VRAM saturation limits frame rate.
                </p>
              </div>

              {/* Bottleneck Scenario Picker */}
              <div className="flex flex-wrap items-center gap-1.5">
                {(
                  [
                    ['live', 'From F1 Settings'],
                    ['compiling', 'Shaders Compiling'],
                    ['gpu-busy', 'GPU Bound'],
                    ['cpu-wait', 'CPU Bound'],
                    ['vram-full', 'VRAM Full'],
                    ['capped', 'Frame Rate Cap'],
                  ] as const
                ).map(([id, label]) => (
                  <button
                    key={id}
                    onClick={() => setAdvisorScenario(id)}
                    className={`px-2.5 py-1 text-xs font-mono cursor-pointer transition-colors ${
                      advisorScenario === id
                        ? 'bg-amber-500/20 text-[#FBBF24] border border-[#FBBF24]/70 font-bold'
                        : 'bg-[#06090E] text-zinc-400 hover:text-zinc-200 border border-zinc-800'
                    }`}
                  >
                    {label}
                  </button>
                ))}
              </div>
            </div>

            {/* Authentic Top-Center F2 Advisor HUD Box */}
            <div className="max-w-3xl mx-auto">
              <div className="flex items-center justify-between text-xs font-mono text-zinc-400 mb-2">
                <span>TOP-CENTER SWAP-CHAIN OVERLAY (68 COLUMNS × 9 LINES)</span>
                <label className="flex items-center gap-2 cursor-pointer text-zinc-300">
                  <input
                    type="checkbox"
                    checked={showFirstStartBanner}
                    onChange={(e) => setShowFirstStartBanner(e.target.checked)}
                  />
                  Include First-Start 60s Notice (FIRST_START)
                </label>
              </div>

              <div className="relative bg-[#0A0E16] border-2 border-[#2ED589] shadow-[0_0_40px_rgba(251,191,36,0.12)] font-mono text-xs sm:text-sm select-none overflow-hidden">
                {/* Amber Corner L-Brackets for F2 Advisor (matching panel_bg shape == ADVISOR) */}
                <div className="pointer-events-none absolute top-0 left-0 w-3.5 h-3.5 border-t-2 border-l-2 border-[#FBBF24]" />
                <div className="pointer-events-none absolute top-0 right-0 w-3.5 h-3.5 border-t-2 border-r-2 border-[#FBBF24]" />
                <div className="pointer-events-none absolute bottom-0 left-0 w-3.5 h-3.5 border-b-2 border-l-2 border-[#FBBF24]" />
                <div className="pointer-events-none absolute bottom-0 right-0 w-3.5 h-3.5 border-b-2 border-r-2 border-[#FBBF24]" />

                {/* Row 0: Headline Band */}
                <div className="bg-[#0E221A] border-b-2 border-[#2ED589] px-4 py-2.5 flex items-center justify-between">
                  <div className="font-bold tracking-wider drop-shadow-[1px_1px_0px_#04060A]">
                    <span className="text-[#34EB98]">
                      {f2AdviceLines[0]?.split('(')[0]}
                    </span>
                    {f2AdviceLines[0]?.includes('(') && (
                      <span className="text-[#38C6F8]">
                        ({f2AdviceLines[0]?.split('(')[1]}
                      </span>
                    )}
                  </div>
                  <span className="text-[11px] text-[#8B9DB4]">
                    F2 TOGGLES · LIVE 500 MS SAMPLE
                  </span>
                </div>

                {/* Advisor Body Rows */}
                <div className="p-3 space-y-1">
                  {f2AdviceLines.slice(1).map((line, idx) => {
                    const isLimit =
                      line.startsWith('LIMIT:') ||
                      line.startsWith('ALSO:') ||
                      line.startsWith('NOTE:');
                    const isTry = line.startsWith('  TRY:');
                    const isFirstStart =
                      line.startsWith('SHOWN FOR 1 MINUTE') ||
                      line.startsWith('THE GAME IS DOING');

                    if (isLimit) {
                      return (
                        <div
                          key={idx}
                          className="relative bg-[#143224] px-3 py-1.5 font-bold text-[#FBBF24] tracking-wider drop-shadow-[1px_1px_0px_#04060A]"
                        >
                          <div className="absolute left-0 top-0 bottom-0 w-1 bg-[#FBBF24]" />
                          {line}
                        </div>
                      );
                    }
                    if (isTry) {
                      return (
                        <div
                          key={idx}
                          className="relative px-3 py-1 font-bold tracking-wider drop-shadow-[1px_1px_0px_#04060A]"
                        >
                          <div className="absolute left-0 top-0 bottom-0 w-1 bg-[#38C6F8]" />
                          <span className="text-[#34EB98]">  TRY:</span>
                          <span className="text-[#38C6F8]">
                            {line.slice(6)}
                          </span>
                        </div>
                      );
                    }
                    if (isFirstStart) {
                      return (
                        <div
                          key={idx}
                          className="bg-[#0E1420] px-3 py-1 text-xs text-[#8B9DB4] tracking-wider"
                        >
                          {line}
                        </div>
                      );
                    }
                    return (
                      <div key={idx} className="px-3 py-1 text-[#F4F7FA]">
                        {line}
                      </div>
                    );
                  })}
                </div>
              </div>
            </div>

            {/* Advisor Architecture & Memory Guard Details */}
            <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
              <div className="bg-[#0A0E16] border border-zinc-800 p-4">
                <div className="text-xs font-mono font-bold text-[#34EB98] mb-1 flex items-center gap-1.5">
                  <Zap className="w-3.5 h-3.5" />
                  Memory Guard Elastic Commit Fix
                </div>
                <p className="text-xs text-zinc-400">
                  When free commit approaches the floor during heavy mesh +
                  pixel shader bursts (1024+ pipelines),{' '}
                  <code>memguard.rs</code> now triggers immediate D3D12 upload &amp;
                  residency trimming and permits one solo emergency compile with
                  a 150 ms retry instead of stalling for 1000 ms.
                </p>
              </div>
              <div className="bg-[#0A0E16] border border-zinc-800 p-4">
                <div className="text-xs font-mono font-bold text-[#38C6F8] mb-1 flex items-center gap-1.5">
                  <Cpu className="w-3.5 h-3.5" />
                  CPU vs GPU Pace Detection
                </div>
                <p className="text-xs text-zinc-400">
                  <code>Advisor::frame</code> compares host GPU timestamp deltas
                  (<code>CARD_CLOCK_US</code>) and submission fence waits
                  against total frame time. When GPU busy &lt; 85%, it guides
                  players toward Frame Generation rather than lowering resolution.
                </p>
              </div>
              <div className="bg-[#0A0E16] border border-zinc-800 p-4">
                <div className="text-xs font-mono font-bold text-[#FBBF24] mb-1 flex items-center gap-1.5">
                  <Play className="w-3.5 h-3.5" />
                  First-Start Auto-Explainer
                </div>
                <p className="text-xs text-zinc-400">
                  On the first launch of a new build (
                  <code>%LOCALAPPDATA%\victory\advisor-shown\&lt;build&gt;</code>
                  ), F2 automatically appears for 60 seconds so players
                  immediately see live shader compilation and FPS limiters.
                </p>
              </div>
            </div>
          </div>
        )}

        {/* TAB 3: F3 STATS PANEL & FRAME TELEMETRY */}
        {activeTab === 'f3-panel' && (
          <div className="grid grid-cols-1 lg:grid-cols-12 gap-6">
            {/* Authentic Upgraded F3 Overlay Box (crates/victory-gpu/src/host/panel.rs) */}
            <div className="lg:col-span-5">
              <div className="flex items-center justify-between text-xs font-mono text-zinc-400 mb-2">
                <span>
                  F3 HUD Overlay · panel.rs (40×13 + 4 Color-Coded Graphs)
                </span>
                <div className="flex items-center gap-1">
                  <button
                    onClick={() => {
                      setFlushNotice(
                        'F8 SOFT FLUSH: RECYCLED RETIRING LISTS & STAGING RING'
                      );
                      setTimeout(() => setFlushNotice(''), 3000);
                    }}
                    className="px-2 py-0.5 bg-[#0A0E16] hover:bg-zinc-800 text-[#38C6F8] border border-zinc-700 cursor-pointer"
                  >
                    F8 Soft Flush
                  </button>
                  <button
                    onClick={() => {
                      setFlushNotice(
                        'F7 HARD FLUSH: EVICTED NON-PINNED HEAPS & DESCRIPTORS'
                      );
                      setTimeout(() => setFlushNotice(''), 3000);
                    }}
                    className="px-2 py-0.5 bg-[#0A0E16] hover:bg-zinc-800 text-[#FBBF24] border border-zinc-700 cursor-pointer"
                  >
                    F7 Hard Flush
                  </button>
                </div>
              </div>

              {flushNotice && (
                <div className="mb-2 px-3 py-1.5 bg-amber-500/15 border border-amber-400/50 text-amber-300 text-xs font-mono">
                  {flushNotice}
                </div>
              )}

              {/* Cyber-Emerald F3 Telemetry Box */}
              <div className="relative bg-[#0A0E16] border-2 border-[#2ED589] shadow-[0_0_40px_rgba(46,213,137,0.14)] font-mono text-xs select-none overflow-hidden">
                {/* Corner L-Brackets */}
                <div className="pointer-events-none absolute top-0 left-0 w-3 h-3 border-t-2 border-l-2 border-[#34EB98]" />
                <div className="pointer-events-none absolute top-0 right-0 w-3 h-3 border-t-2 border-r-2 border-[#34EB98]" />
                <div className="pointer-events-none absolute bottom-0 left-0 w-3 h-3 border-b-2 border-l-2 border-[#34EB98]" />
                <div className="pointer-events-none absolute bottom-0 right-0 w-3 h-3 border-b-2 border-r-2 border-[#34EB98]" />

                {/* Top 2 Header Rows (palette.header_bg) */}
                <div className="bg-[#0E221A] border-b-2 border-[#2ED589] px-4 py-2.5 space-y-1">
                  <div className="font-bold tracking-wider drop-shadow-[1px_1px_0px_#04060A] flex items-center justify-between">
                    <span className="text-[#34EB98]">
                      FPS {perfMetrics.nativeFps}  FRAME {perfMetrics.frameMs} MS
                    </span>
                    <span className="text-[#FBBF24]">
                      LONGEST {perfMetrics.longestMs}
                    </span>
                  </div>
                  <div className="text-[#38C6F8] font-bold tracking-wider drop-shadow-[1px_1px_0px_#04060A]">
                    {perfMetrics.isSeriesS ? 'SERIES S' : 'SERIES X'}  BUILD
                    1.0.2.1-GPU-WORK
                  </div>
                </div>

                {/* Rows 2..12 */}
                <div className="px-4 py-2.5 space-y-1 tracking-wider drop-shadow-[1px_1px_0px_#04060A]">
                  <div>
                    <span className="text-[#F4F7FA]">SCENE </span>
                    <span className="text-[#38C6F8] font-semibold">
                      {perfMetrics.sceneRes}  OUTPUT {perfMetrics.outRes}
                    </span>
                  </div>
                  <div>
                    <span className="text-[#F4F7FA]">DLSS </span>
                    <span className="text-[#38C6F8] font-semibold">
                      {perfMetrics.dlss.toUpperCase()}  PRESET{' '}
                      {(
                        settings['VICTORY_DLSS_PRESET'] || 'K'
                      ).toUpperCase()}
                    </span>
                  </div>
                  <div>
                    {perfMetrics.effectiveMult > 1 ? (
                      <>
                        <span className="text-[#F4F7FA]">FRAME </span>
                        <span className="text-[#38C6F8] font-semibold">
                          GEN ON {perfMetrics.effectiveMult}X  SHOWN{' '}
                          {perfMetrics.presentedFps} FPS
                        </span>
                      </>
                    ) : (
                      <span className="text-[#8B9DB4]">FRAME GEN OFF</span>
                    )}
                  </div>
                  <div>
                    {perfMetrics.rayTracing ? (
                      <>
                        <span className="text-[#F4F7FA]">RAY </span>
                        <span className="text-[#38C6F8] font-semibold">
                          TRACING ON
                        </span>
                      </>
                    ) : (
                      <span className="text-[#8B9DB4]">RAY TRACING OFF</span>
                    )}
                  </div>
                  <div>
                    <span className="text-[#F4F7FA]">
                      GPU BUSY {perfMetrics.gpuMs} MS{' '}
                    </span>
                    <span className="text-[#38C6F8]">
                      WAITS FOR GPU {perfMetrics.waitMs}
                    </span>
                  </div>
                  <div className="text-[#F4F7FA]">
                    DRAWS 2840  DROPPED 0
                  </div>
                  <div>
                    <span className="text-[#F4F7FA]">RAM </span>
                    <span className="text-[#38C6F8]">
                      {perfMetrics.ramGb} GB
                    </span>
                  </div>
                  <div>
                    <span className="text-[#F4F7FA]">VRAM </span>
                    <span className="text-[#38C6F8]">
                      {perfMetrics.vramGb}/{perfMetrics.budgetGb} GB  SHARED 0.4
                    </span>
                  </div>
                  <div>
                    <span className="text-[#F4F7FA]">CPU </span>
                    <span className="text-[#38C6F8]">GAME 42%  PC 54%</span>
                  </div>
                  <div>
                    <span className="text-[#F4F7FA]">FREE </span>
                    <span className="text-[#38C6F8]">
                      RAM 14.2/32 GB  COMMIT LEFT 18.4
                    </span>
                  </div>
                  <div className="text-[#8B9DB4]">
                    THIS PANEL 14 US A FRAME
                  </div>

                  {/* Color-coded Row 12 Legend matching panel_fg */}
                  <div className="pt-1 font-bold">
                    <span className="text-[#8B9DB4]">GRAPHS 2 MIN: </span>
                    <span className="text-[#34EB98]">FPS/60 </span>
                    <span className="text-[#38C6F8]">CPU </span>
                    <span className="text-[#FBBF24]">RAM/PC </span>
                    <span className="text-[#38C6F8]">VRAM</span>
                  </div>
                </div>

                {/* 4 History Bar Graphs in Recessed Wells (palette.well_bg) */}
                <div className="px-4 pb-3.5 space-y-2">
                  {[
                    {
                      label: 'FPS/60',
                      pct: Math.min(
                        100,
                        (Number(perfMetrics.presentedFps) / 60) * 100
                      ),
                      barClass: 'bg-[#34EB98]',
                      textClass: 'text-[#34EB98]',
                    },
                    {
                      label: 'CPU',
                      pct: Math.min(
                        100,
                        (Number(perfMetrics.cpuMs) / 50) * 100
                      ),
                      barClass: 'bg-[#38C6F8]',
                      textClass: 'text-[#38C6F8]',
                    },
                    {
                      label: 'RAM/PC',
                      pct: Math.min(
                        100,
                        (Number(perfMetrics.ramGb) / 32) * 100
                      ),
                      barClass: 'bg-[#FBBF24]',
                      textClass: 'text-[#FBBF24]',
                    },
                    {
                      label: 'VRAM',
                      pct: Math.min(
                        100,
                        (Number(perfMetrics.vramGb) /
                          Number(perfMetrics.budgetGb)) *
                          100
                      ),
                      barClass:
                        Number(perfMetrics.vramGb) /
                          Number(perfMetrics.budgetGb) >
                        0.85
                          ? 'bg-[#FBBF24]'
                          : 'bg-[#38C6F8]',
                      textClass: 'text-[#38C6F8]',
                    },
                  ].map((g, idx) => (
                    <div key={g.label}>
                      <div className="relative h-5 bg-[#0E1420] border-l-2 border-b border-dotted border-[#243E36] flex items-end gap-[1px] px-0.5 pt-0.5">
                        {/* Mid-height guide rule */}
                        <div className="pointer-events-none absolute left-0 right-0 top-1/2 border-t border-dashed border-[#243E36]/60" />
                        {Array.from({ length: 48 }).map((_, barIdx) => {
                          const wave =
                            Math.sin(barIdx * 0.45 + idx * 1.7) * 7 +
                            Math.cos(barIdx * 0.2 - idx) * 4;
                          const heightPct = Math.max(
                            10,
                            Math.min(100, g.pct + wave)
                          );
                          return (
                            <div
                              key={barIdx}
                              className={`flex-1 ${g.barClass} opacity-90`}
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
                <div className="bg-[#0A0E16] border border-zinc-800 p-4">
                  <div className="flex items-center gap-2 text-zinc-400 text-xs mb-1">
                    <Gauge className="w-4 h-4 text-[#34EB98]" />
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

                <div className="bg-[#0A0E16] border border-zinc-800 p-4">
                  <div className="flex items-center gap-2 text-zinc-400 text-xs mb-1">
                    <Cpu className="w-4 h-4 text-[#38C6F8]" />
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

                <div className="bg-[#0A0E16] border border-zinc-800 p-4">
                  <div className="flex items-center gap-2 text-zinc-400 text-xs mb-1">
                    <HardDrive className="w-4 h-4 text-[#FBBF24]" />
                    Unified Memory Split
                  </div>
                  <div className="text-2xl font-bold font-mono text-white">
                    {perfMetrics.vramGb} GB VRAM
                  </div>
                  <div className="text-xs text-zinc-400 mt-1">
                    {perfMetrics.ramGb} GB Host RAM · Elastic Commit Floor
                  </div>
                </div>
              </div>

              <div className="bg-[#0A0E16] border border-zinc-800 p-5 space-y-4">
                <h3 className="text-sm font-mono font-bold text-white flex items-center gap-2">
                  <Sparkles className="w-4 h-4 text-[#34EB98]" />
                  VIctory-NVIDIA-gpu-work Host Present &amp; Memory Guard
                  Pipeline
                </h3>
                <div className="space-y-3 text-xs text-zinc-300 font-mono">
                  <div className="p-3 bg-[#06090E] border border-zinc-800">
                    <div className="text-[#34EB98] font-bold mb-1">
                      1. Elastic Memory Guard &amp; Solo Pipeline Compilation
                      (memguard.rs / pipeline/make.rs)
                    </div>
                    <p className="text-zinc-400 font-sans">
                      Prevents pipeline compilation hangs when system commit
                      tightens around 850–950 MB free. Automatically trims idle
                      D3D12 upload buffers and cold residency heaps, uses an
                      elastic commit floor (256 MB base, 128 MB for a solo
                      thread when no other workers are compiling), and retries
                      deferred pipelines after 150 ms.
                    </p>
                  </div>
                  <div className="p-3 bg-[#06090E] border border-zinc-800">
                    <div className="text-[#38C6F8] font-bold mb-1">
                      2. Multi-Format Cyber HUD Overlay Renderer (font.rs /
                      menu.rs / panel.rs)
                    </div>
                    <p className="text-zinc-400 font-sans">
                      Paints the F1 Settings Menu, F2 Performance Advisor, and
                      F3 Telemetry Panel directly into 256-byte pitched D3D12
                      upload rings across all 4 swap-chain formats (
                      <code>R8G8B8A8_UNORM</code>, <code>B8G8R8A8_UNORM</code>,{' '}
                      <code>R10G10B10A2_UNORM</code>, and HDR{' '}
                      <code>R16G16B16A16_FLOAT</code>) with compile-time half-float
                      and 10-bit pixel palettes.
                    </p>
                  </div>
                </div>
              </div>
            </div>
          </div>
        )}

        {/* TAB 4: RDNA2 (GFX10) -> SM 6.6 DXIL SHADER TRANSLATOR */}
        {activeTab === 'shader-translator' && (
          <div className="space-y-6">
            <div className="flex flex-col md:flex-row md:items-center justify-between gap-4 bg-[#0A0E16] border border-zinc-800 p-4">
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
                    className={`px-3 py-1.5 text-xs font-mono cursor-pointer transition-colors ${
                      !isCustomMode && selectedShaderHash === sample.hash
                        ? 'bg-[#143224] text-[#34EB98] border border-[#2ED589]'
                        : 'bg-zinc-900 text-zinc-300 hover:bg-zinc-800 border border-zinc-800'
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
                  className={`px-3 py-1.5 text-xs font-mono cursor-pointer transition-colors ${
                    isCustomMode
                      ? 'bg-[#143224] text-[#34EB98] border border-[#2ED589]'
                      : 'bg-zinc-900 text-zinc-300 hover:bg-zinc-800 border border-zinc-800'
                  }`}
                >
                  Custom GFX10 Probe
                </button>
              </div>
            </div>

            {/* Metadata Banner */}
            <div className="grid grid-cols-2 sm:grid-cols-5 gap-3 text-xs font-mono">
              <div className="bg-[#0A0E16] border border-zinc-800 p-3">
                <span className="text-zinc-500 block">BLAKE3 HASH PREFIX</span>
                <span className="text-[#34EB98] font-semibold">
                  {selectedShader.hash}
                </span>
              </div>
              <div className="bg-[#0A0E16] border border-zinc-800 p-3">
                <span className="text-zinc-500 block">TARGET STAGE</span>
                <span className="text-white font-semibold">
                  {selectedShader.stage}
                </span>
              </div>
              <div className="bg-[#0A0E16] border border-zinc-800 p-3">
                <span className="text-zinc-500 block">CONSOLE / HOST WAVE</span>
                <span className="text-white font-semibold">
                  Wave{selectedShader.waveSize} → Host Wave32
                </span>
              </div>
              <div className="bg-[#0A0E16] border border-zinc-800 p-3">
                <span className="text-zinc-500 block">USER DATA (b0)</span>
                <span className="text-white font-semibold">
                  {selectedShader.rootUserDataDwords} dwords
                </span>
              </div>
              <div className="bg-[#0A0E16] border border-zinc-800 p-3">
                <span className="text-zinc-500 block">PIPELINE STATUS</span>
                <span className="text-[#FBBF24] font-semibold uppercase">
                  {selectedShader.status}
                </span>
              </div>
            </div>

            <div className="bg-[#0A0E16] border border-zinc-800 p-3 text-xs text-zinc-300">
              <strong className="text-[#34EB98] font-mono">
                Translator Note:{' '}
              </strong>
              {selectedShader.notes}
            </div>

            {/* 4-Stage Compiler Pass View */}
            <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
              {/* Stage 1: GFX10 Disassembly */}
              <div className="bg-[#0A0E16] border border-zinc-800 p-4 flex flex-col">
                <div className="flex items-center justify-between mb-2">
                  <span className="text-xs font-mono font-semibold text-[#34EB98]">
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
                    className="w-full bg-[#06090E] border border-zinc-800 p-3 text-xs font-mono text-zinc-200 focus:outline-none focus:border-[#2ED589]"
                  />
                ) : (
                  <pre className="bg-[#06090E] border border-zinc-800 p-3 text-xs font-mono text-zinc-200 overflow-x-auto flex-1">
                    {selectedShader.gfx10Asm.join('\n')}
                  </pre>
                )}
              </div>

              {/* Stage 2: SSA IR */}
              <div className="bg-[#0A0E16] border border-zinc-800 p-4 flex flex-col">
                <div className="flex items-center justify-between mb-2">
                  <span className="text-xs font-mono font-semibold text-[#38C6F8]">
                    2. ir::build (SSA &amp; EXEC Mask Tracking)
                  </span>
                  <span className="text-[11px] font-mono text-zinc-500">
                    crates/victory-shader/src/ir.rs
                  </span>
                </div>
                <pre className="bg-[#06090E] border border-zinc-800 p-3 text-xs font-mono text-zinc-200 overflow-x-auto flex-1">
                  {selectedShader.ssaIr.join('\n')}
                </pre>
              </div>

              {/* Stage 3: Structurised & Resource-Tracked IR */}
              <div className="bg-[#0A0E16] border border-zinc-800 p-4 flex flex-col">
                <div className="flex items-center justify-between mb-2">
                  <span className="text-xs font-mono font-semibold text-purple-400">
                    3. structure + resource::track (EXEC Removed &amp; Heap
                    Tracing)
                  </span>
                  <span className="text-[11px] font-mono text-zinc-500">
                    crates/victory-shader/src/structure.rs
                  </span>
                </div>
                <pre className="bg-[#06090E] border border-zinc-800 p-3 text-xs font-mono text-zinc-200 overflow-x-auto flex-1">
                  {selectedShader.structuredIr.join('\n')}
                </pre>
              </div>

              {/* Stage 4: LLVM 3.7 DXIL Bitcode Emission */}
              <div className="bg-[#0A0E16] border border-zinc-800 p-4 flex flex-col">
                <div className="flex items-center justify-between mb-2">
                  <span className="text-xs font-mono font-semibold text-[#FBBF24]">
                    4. emit::lower → SM 6.6 DXIL Container
                  </span>
                  <span className="text-[11px] font-mono text-zinc-500">
                    crates/victory-shader/src/emit/lower.rs
                  </span>
                </div>
                <pre className="bg-[#06090E] border border-zinc-800 p-3 text-xs font-mono text-[#34EB98] overflow-x-auto flex-1">
                  {selectedShader.dxilBitcode.join('\n')}
                </pre>
              </div>
            </div>
          </div>
        )}

        {/* TAB 5: HLE IMPORT CENSUS & LOADER RESOLUTION */}
        {activeTab === 'hle-census' && (
          <div className="space-y-6">
            <div className="flex flex-col md:flex-row md:items-center justify-between gap-4 bg-[#0A0E16] border border-zinc-800 p-4">
              <div>
                <h2 className="text-sm font-semibold text-white flex items-center gap-2">
                  <ShieldCheck className="w-4 h-4 text-[#34EB98]" />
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
                  className="bg-[#06090E] border border-zinc-800 px-3 py-1.5 text-xs font-mono text-zinc-200 w-64 focus:outline-none focus:border-[#2ED589]"
                />
                <label className="flex items-center gap-2 text-xs font-mono text-zinc-300 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={strictMode}
                    onChange={(e) => setStrictMode(e.target.checked)}
                    className="border-zinc-700"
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
                    className="bg-[#0A0E16] border border-zinc-800 p-4 flex flex-col justify-between gap-3"
                  >
                    <div>
                      <div className="flex items-start justify-between gap-2">
                        <span className="font-mono text-xs font-bold text-white">
                          {mod.dllPattern}
                        </span>
                        <span
                          className={`text-[10px] font-mono px-2 py-0.5 border ${
                            isStrictUnresolved
                              ? 'bg-rose-500/15 text-rose-300 border-rose-500/30'
                              : mod.resolution === 'victory-hle'
                                ? 'bg-emerald-500/15 text-[#34EB98] border-emerald-500/30'
                                : mod.resolution === 'HostPolicy (Win32)'
                                  ? 'bg-sky-500/15 text-[#38C6F8] border-sky-500/30'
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
                        <span className="text-[#34EB98]">
                          {isStrictUnresolved ? 0 : mod.implementedCount}/
                          {mod.totalImports} covered
                        </span>
                      </div>
                      <div className="flex flex-wrap gap-1">
                        {mod.keyExports.map((exp) => (
                          <span
                            key={exp}
                            className="text-[11px] font-mono px-1.5 py-0.5 bg-[#06090E] border border-zinc-800 text-zinc-300"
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
