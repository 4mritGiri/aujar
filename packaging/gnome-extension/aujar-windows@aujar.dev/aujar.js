// Running the `aujar` command from the shell, without blocking it.

import Gio from 'gi://Gio';
import GLib from 'gi://GLib';

// The aujar that installed this extension (`aujar gnome-extension install` writes its path
// to `aujar-path`), so the extension and the commands it runs are the same version.
function installedBy() {
    try {
        const [folder] = GLib.filename_from_uri(import.meta.url);
        const file = GLib.build_filenamev([GLib.path_get_dirname(folder), 'aujar-path']);
        const [, bytes] = GLib.file_get_contents(file);

        return new TextDecoder().decode(bytes).trim() || null;
    } catch {
        return null;
    }
}

// The shell's PATH often lacks ~/.local/bin, where Aujar installs itself, and may hold an older
// packaged /usr/bin/aujar: the installing aujar first, then ~/.local/bin, then PATH.
function aujarProgram() {
    const candidates = [
        installedBy(),
        GLib.build_filenamev([GLib.get_home_dir(), '.local', 'bin', 'aujar']),
        GLib.find_program_in_path('aujar'),
        '/usr/local/bin/aujar',
        '/usr/bin/aujar',
    ];

    return candidates.find(path => path && GLib.file_test(path, GLib.FileTest.IS_EXECUTABLE)) ?? null;
}

// Run `aujar <args>` and call `done(stdout, error)` when it ends. Its output is not waited for
// on the shell's main loop.
export function runAujar(args, done = () => {}) {
    const program = aujarProgram();

    if (!program) {
        done(null, 'the aujar command is not installed');
        return;
    }

    let process;

    try {
        process = Gio.Subprocess.new([program, ...args],
            Gio.SubprocessFlags.STDOUT_PIPE | Gio.SubprocessFlags.STDERR_PIPE);
    } catch (error) {
        done(null, error.message);
        return;
    }

    process.communicate_utf8_async(null, null, (proc, result) => {
        try {
            const [, stdout, stderr] = proc.communicate_utf8_finish(result);

            if (proc.get_successful())
                done(stdout, null);
            else
                done(null, explain(program, (stderr || stdout || 'aujar failed').trim()));
        } catch (error) {
            done(null, error.message);
        }
    });
}

// An aujar too old for this extension says so in a line, not with its whole usage text.
function explain(program, message) {
    if (/unrecognized subcommand|unexpected argument/.test(message))
        return `${program} is older than this extension. Run \`aujar gnome-extension install\` from the new Aujar.`;

    return message.split('\n')[0];
}

// Run `aujar <args> --json` and call `done(object, error)`.
export function runAujarJson(args, done) {
    runAujar([...args, '--json'], (stdout, error) => {
        if (error) {
            done(null, error);
            return;
        }

        try {
            done(JSON.parse(stdout), null);
        } catch (parseError) {
            done(null, `unexpected answer from aujar: ${parseError.message}`);
        }
    });
}

// An icon shipped with the extension (`icons/<name>.svg`).
export function extensionIcon(extension, name) {
    return Gio.icon_new_for_string(`${extension.path}/icons/${name}.svg`);
}
