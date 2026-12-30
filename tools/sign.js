// Signs a setup for the program's updater: node tools/sign.js <setup.exe> <version> writes <setup.exe>.sig.
// The private key stays outside the repository. Without it no installed program accepts a new version.
const fs = require('fs'), crypto = require('crypto');
const KEY = process.env.ARCTICFOX_UPDATE_KEY || 'D:/Arcticfox/update-key/update.pem';
const [file, version] = process.argv.slice(2);
if (file === '--new') {
    const { privateKey, publicKey } = crypto.generateKeyPairSync('ed25519');
    fs.writeFileSync(KEY, privateKey.export({ type: 'pkcs8', format: 'pem' }), { flag: 'wx' });
    console.log(publicKey.export({ type: 'spki', format: 'der' }).subarray(-32).toString('hex'));
} else {
    if (!/^\d+\.\d+\.\d+$/.test(version || '')) throw new Error('usage: sign.js <setup.exe> <version>');
    const sha = crypto.createHash('sha256').update(fs.readFileSync(file)).digest('hex');
    const sig = crypto.sign(null, Buffer.from(`arcticfox ${version} ${sha}`), fs.readFileSync(KEY, 'utf8'));
    fs.writeFileSync(file + '.sig', sig.toString('hex'));
    console.log('signed', file);
}
