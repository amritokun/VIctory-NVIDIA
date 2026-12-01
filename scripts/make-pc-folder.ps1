# Assemble le dossier « Version PC » : le lanceur, la couche compilée et ses réglages, rangés à part. Aucun fichier
# du jeu n'y est copié : le lanceur pointe vers le dossier du jeu du joueur. À relancer après chaque compilation.
#   scripts\make-pc-folder.ps1 -Dest 'D:\Games\VIctory - Version PC'
param([Parameter(Mandatory)][string]$Dest)
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent
$exe = Join-Path $repo 'target\release\victory.exe'
if (-not (Test-Path $exe)) { throw "Pas de $exe : compile d'abord (cargo build --release -p victory)." }
$engine = Join-Path $Dest 'moteur'
foreach ($d in $Dest, $engine, (Join-Path $engine 'target\release'), (Join-Path $engine 'scripts\leave-out'), (Join-Path $engine 'scripts\data-patch'), (Join-Path $Dest 'reglages')) { New-Item -ItemType Directory -Force -Path $d | Out-Null }
Copy-Item $exe (Join-Path $engine 'target\release\victory.exe') -Force
foreach ($f in 'play-foxhound.ps1', 'launcher-pc.ps1', 'ssd-hot-files.ps1') { Copy-Item (Join-Path $PSScriptRoot $f) (Join-Path $engine 'scripts') -Force }
Copy-Item (Join-Path $PSScriptRoot 'leave-out\*.txt') (Join-Path $engine 'scripts\leave-out') -Force
Copy-Item (Join-Path $PSScriptRoot 'data-patch\*.txt') (Join-Path $engine 'scripts\data-patch') -Force
foreach ($f in 'LICENSE', 'README.md') { if (Test-Path (Join-Path $repo $f)) { Copy-Item (Join-Path $repo $f) $engine -Force } }
# Les fichiers NVIDIA déjà téléchargés (DLSS, menu F1 du jeu), s'il y en a.
if (Test-Path (Join-Path $repo 'nvidia-sdk')) { Copy-Item (Join-Path $repo 'nvidia-sdk') $engine -Recurse -Force }
# Les choix du menu F1 : gardés s'ils existent déjà dans le dossier, sinon repris du dépôt.
$menu = Join-Path $engine 'victory-settings.txt'
if (-not (Test-Path $menu) -and (Test-Path (Join-Path $repo 'victory-settings.txt'))) { Copy-Item (Join-Path $repo 'victory-settings.txt') $menu }
# Les réglages du lanceur déjà faits (dossier du jeu, shaders prêts), repris une fois.
$state = Join-Path $Dest 'reglages\lanceur.json'
$old = Join-Path $env:LOCALAPPDATA 'victory\lanceur.json'
if (-not (Test-Path $state) -and (Test-Path $old)) { Copy-Item $old $state }
Set-Content (Join-Path $Dest 'Jouer.cmd') -Encoding ASCII -Value @(
    '@echo off'
    'rem Ouvre le lanceur de la Version PC.'
    'start "" powershell -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "%~dp0moteur\scripts\launcher-pc.ps1"'
)
$readme = @'
VIctory - Version PC
====================

Double-clique sur Jouer.cmd.

Ce dossier ne contient AUCUN fichier du jeu. Il contient seulement de quoi lancer ta propre copie du jeu
(Xbox Series) sur ton PC : le lanceur, la couche VIctory compilée et tes réglages. Le lanceur te demande
le dossier de ton jeu (celui qui contient game_scarlett_master.exe) la première fois.

Dans le lanceur
  Jouer        prépare les shaders (une seule fois, environ 6 minutes, avec un pourcentage) puis lance le jeu
  Graphismes   préréglages Minimum / Recommandé / Qualité, définition, limite d'images, particules, reflets
  Touches      choisis la touche du clavier de chaque bouton de la manette ; une manette branchée marche aussi
  Mon PC       vérifie la mémoire, le fichier d'échange, les disques, et propose de corriger ce qui gêne

Dans le jeu
  F1   réglages de la couche        F3   compteur d'images et statistiques

Ce qu'il faut savoir
  - Le jeu tourne par une couche de compatibilité, limitée par le processeur. Mesuré sur Ryzen 5 3600 et
    RTX 3060 : 9 images par seconde sans DLSS, 11 avec DLSS Performance, environ 22 affichées avec la
    génération d'images FSR 3 (page Graphismes, cartes RTX). Les auteurs de la couche mesurent environ
    35 images par seconde sur un processeur 16 coeurs avec une RTX 5080.
  - Minimum conseillé : 12 Go de mémoire, carte graphique 6 Go, fichier d'échange de 24 Go sur un SSD.
  - La première visite d'un lieu charge depuis le disque dur ; les suivantes depuis le SSD (miroir).

Dossiers
  Jouer.cmd    le lanceur
  reglages\    tes réglages : lanceur.json (graphismes, dossier du jeu), touches.txt (touches du clavier)
  moteur\      la couche VIctory (GPL-3.0, voir moteur\LICENSE) et ses scripts ; ne rien y modifier à la main

Journaux des parties : %LOCALAPPDATA%\victory\logs
'@
[IO.File]::WriteAllText((Join-Path $Dest 'LISEZ-MOI.txt'), $readme, (New-Object Text.UTF8Encoding $true))
"Dossier prêt : $Dest"
Get-ChildItem $Dest -Recurse -File | Measure-Object Length -Sum | ForEach-Object { '{0} fichiers, {1:N0} Mo' -f $_.Count, ($_.Sum / 1MB) }
