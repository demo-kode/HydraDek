# Called from a freshly extracted offline source bundle on Windows.
param([Parameter(Mandatory)][string]$OutDir)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$env:RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=/builder --remap-path-prefix=$($env:USERPROFILE.Replace('\','/'))=/builder"
cargo build --release --bin hdek --frozen
$app = 'target/release/hdek.exe'
& $app --version
$upstream = (Resolve-Path ../whisper).Path
cmake -S voice -B target/voice -A x64 "-DFETCHCONTENT_SOURCE_DIR_WHISPER_CPP=$upstream" -DFETCHCONTENT_FULLY_DISCONNECTED=ON
cmake --build target/voice --config Release --target hdek-voice --parallel 2
dotnet tool install wix --version 4.0.6 --tool-path target/wix
$wix = 'target/wix/wix.exe'
python packaging/build.py msi --app $app --voice target/voice/Release/hdek-voice.exe --out $OutDir --wix $wix
python scripts/check_release.py --wix $wix (Get-ChildItem -LiteralPath $OutDir -Filter '*.msi').FullName
