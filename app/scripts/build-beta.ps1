param()
$ErrorActionPreference='Stop'
Set-Location (Join-Path $PSScriptRoot '..')
$repo=(Resolve-Path '..').Path
$versions=@((Get-Content package.json -Raw | ConvertFrom-Json).version,(Get-Content src-tauri/tauri.conf.json -Raw | ConvertFrom-Json).version)
if(@($versions | Where-Object {$_ -ne '0.1.0-beta.1'}).Count){throw 'Beta version mismatch'}
foreach($name in 'SEEKGRAIN_SKIP_LLAMA_BUILD','SEEKGRAIN_SKIP_ONNXRUNTIME_BUILD','SEEKGRAIN_LLAMA_BACKEND','CARGO_TARGET_DIR','TAURI_CONFIG','CARGO_ENCODED_RUSTFLAGS'){
 if([Environment]::GetEnvironmentVariable($name)){throw "Unset build override $name before release"}
}
$oldFlags=$env:RUSTFLAGS
try {
 $cargoRoot=if($env:CARGO_HOME){$env:CARGO_HOME}else{Join-Path $env:USERPROFILE '.cargo'}
 $env:RUSTFLAGS="--remap-path-prefix=$repo=/src/seekgrain --remap-path-prefix=$cargoRoot=/cargo -C link-arg=/DEBUG:NONE"
 npm run tauri build -- -- --locked
 if($LASTEXITCODE){throw "Beta build failed: $LASTEXITCODE"}
} finally {$env:RUSTFLAGS=$oldFlags}
