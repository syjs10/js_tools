import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const notarize = process.argv.includes('--notarize');
const argumentsList = process.argv.slice(2);
let target;
const identity = process.env.APPLE_SIGNING_IDENTITY || '-';
const profile = process.env.JSTOOLS_NOTARY_PROFILE;
const run = (command, args, extra = {}) => execFileSync(command, args, { cwd: root, stdio: 'inherit', ...extra });

try {
  if (process.platform !== 'darwin') throw new Error('macOS 安装包需要在 Mac 上生成。');
  for (let index = 0; index < argumentsList.length; index++) {
    const argument = argumentsList[index];
    if (argument === '--notarize') continue;
    if (argument === '--target' && !target && ['aarch64-apple-darwin', 'x86_64-apple-darwin'].includes(argumentsList[index + 1])) { target = argumentsList[++index]; continue; }
    throw new Error('支持的参数：--notarize、--target aarch64-apple-darwin 或 x86_64-apple-darwin');
  }
  if (notarize) {
    if (!identity.startsWith('Developer ID Application:')) throw new Error('正式分发需要在 APPLE_SIGNING_IDENTITY 中指定有效的 Developer ID Application 证书。');
    if (!profile) throw new Error('请设置 JSTOOLS_NOTARY_PROFILE，使用已保存的 notarytool 钥匙串配置。');
    const identities = execFileSync('security', ['find-identity', '-v', '-p', 'codesigning'], { encoding: 'utf8' });
    if (!identities.includes('"' + identity + '"')) throw new Error('钥匙串中没有指定的有效代码签名证书。');
  }

  run(process.execPath, ['node_modules/vue-tsc/bin/vue-tsc.js', '--noEmit']);
  run(process.execPath, ['node_modules/vite/bin/vite.js', 'build']);
  const config = { build: { beforeBuildCommand: '' }, bundle: { macOS: { signingIdentity: identity, hardenedRuntime: true } } };
  const environment = { ...process.env, APPLE_SIGNING_IDENTITY: identity };
  // The release path below performs explicit notarization after both artifacts are verified.
  for (const key of ['APPLE_ID', 'APPLE_PASSWORD', 'APPLE_TEAM_ID', 'APPLE_API_ISSUER', 'APPLE_API_KEY', 'APPLE_API_KEY_PATH']) delete environment[key];
  const tauriArguments = ['node_modules/@tauri-apps/cli/tauri.js', 'build', '--bundles', 'app,dmg', '--config', JSON.stringify(config)];
  if (target) tauriArguments.push('--target', target);
  run(process.execPath, tauriArguments, { env: environment });

  const bundle = join(root, 'src-tauri/target', target || '', 'release/bundle');
  const app = join(bundle, 'macos/JSTools.app');
  const version = JSON.parse(readFileSync(join(root, 'src-tauri/tauri.conf.json'), 'utf8')).version;
  const arch = target ? target.startsWith('aarch64-') ? 'aarch64' : 'x64' : process.arch === 'arm64' ? 'aarch64' : 'x64';
  const dmg = join(bundle, 'dmg', 'JSTools_' + version + '_' + arch + '.dmg');
  if (!existsSync(app) || !existsSync(dmg)) throw new Error('未找到本次生成的应用或 DMG。');
  run('codesign', ['--verify', '--deep', '--strict', '--verbose=2', app]);
  // Sign the container before notarization; never modify the signed app's resources afterward.
  const signing = ['--force', '--sign', identity];
  if (identity !== '-') signing.push('--timestamp');
  run('codesign', [...signing, dmg]);
  run('codesign', ['--verify', '--strict', '--verbose=2', dmg]);
  run('hdiutil', ['verify', dmg]);

  if (notarize) {
    const response = execFileSync('xcrun', ['notarytool', 'submit', dmg, '--keychain-profile', profile, '--wait', '--output-format', 'json'], { cwd: root, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] });
    const submission = JSON.parse(response);
    if (submission.status !== 'Accepted') throw new Error('Apple 公证未通过：' + submission.status + '。请用 notarytool log 查看提交 ' + submission.id + ' 的详情。');
    for (const artifact of [app, dmg]) {
      run('xcrun', ['stapler', 'staple', artifact]);
      run('xcrun', ['stapler', 'validate', artifact]);
    }
    run('spctl', ['--assess', '--type', 'execute', '--verbose=2', app]);
    console.log('Developer ID 签名、公证和 Gatekeeper 检查通过。');
  } else {
    console.log(identity === '-' ? '已生成完整临时签名的本地安装包。此包未经过 Apple 公证，不保证通过下载后的 Gatekeeper 检查。' : '已完成签名；正式分发请使用 package:macos:release 进行公证。');
  }
  console.log('DMG：' + dmg);
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
