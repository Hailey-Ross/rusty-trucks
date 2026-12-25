"""Setup step for RecompLauncher and other launchers that read recomplauncher.json (doc 50).

Runs the same conversion as setup.py's headless mode, without a window, and prints the launcher's progress protocol:
`progress <0-1> <text>` lines while it works, `wrong-input game <reason>` for a source that is not a Skate 3 copy, and
the reason last on a failure. Exit 0 = ready, 1 = wrong input, 2 = setup failed.

Windows: support/skate3setup.exe --task tools/recomplauncher_prepare.py ... (recomplauncher-setup.cmd)
Linux / macOS: python3 tools/recomplauncher_prepare.py ... (recomplauncher-setup.sh)
"""
from pathlib import Path
import argparse,sys,traceback

ROOT=Path(getattr(sys,'_MEIPASS',Path(__file__).resolve().parents[1]))
if str(ROOT) not in sys.path:sys.path.insert(0,str(ROOT))

WRONG_COPY='Pick your Skate 3 Xbox 360 disc image (.iso), or the extracted game folder with default.xex in it.'
# Text from install.py / setup_state.py that means the picked copy is the problem, not the conversion.
WRONG_COPY_ERRORS=('Select the same Xbox game edition','Keep the Skate 3 game content beside default.xex',
                   'Select your Skate 3 default.xex','Select default.xex inside','Select an existing Skate 3',
                   'Select an Xbox 360 Skate 3 ISO')


class LauncherProgress:
    """A setup `report` callable (with the counted `.progress`) that prints the launcher's progress lines.

    Only the maps stage is counted (install.py), so the fraction follows it, never goes back, and stays below 1 until
    setup has finished; other steps repeat the last fraction with their own text."""

    def __init__(self,out=None):
        self.out=out
        self.fraction=0.0

    def line(self,text):
        text=' '.join(str(text).split())
        stream=self.out or sys.stdout
        stream.write(f'progress {self.fraction:.3f} {text}\n')
        stream.flush()

    def __call__(self,text):
        self.line(text)

    def progress(self,done,total,text):
        if total>0:self.fraction=max(self.fraction,min(max(done/total,0.0),1.0)*0.95)
        self.line(text)

    def finish(self,text):
        self.fraction=1.0
        self.line(text)


def wrong_copy(source,installed_before):
    """The reason a picked source cannot be a Skate 3 copy, or None."""
    from tools.asset_pipeline.setup_state import source_directory
    if not source.exists():return 'That file or folder is not there anymore.'+WRONG_COPY
    if source.is_file():
        if source.suffix.lower()=='.iso' or source.name.lower()=='default.xex':
            if source.name.lower()=='default.xex':
                try:source_directory(source,require_core=not installed_before)
                except RuntimeError as error:return str(error)+'. '+WRONG_COPY
            return None
        return WRONG_COPY
    try:source_directory(source,require_core=not installed_before)
    except RuntimeError as error:return str(error)+'. '+WRONG_COPY
    return None


def utf8_output():
    for stream in (sys.stdout,sys.stderr):
        try:stream.reconfigure(encoding='utf-8',errors='replace')
        except (AttributeError,ValueError,OSError):pass


def main(argv=None):
    utf8_output()
    parser=argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument('--base',type=Path,required=True,help='the package data folder (data beside the game)')
    parser.add_argument('--game-exe',type=Path,required=True)
    parser.add_argument('--source',type=Path,required=True,help='Xbox 360 ISO, default.xex, or the extracted game folder')
    args=parser.parse_args(argv)
    from tools.asset_pipeline.versions import installed
    installed_before=installed(args.base) is not None
    reason=wrong_copy(args.source,installed_before)
    if reason:
        print('wrong-input game '+reason,flush=True)
        return 1
    report=LauncherProgress()
    report('Starting setup' if not installed_before else 'Checking your game files')
    try:
        from tools.asset_pipeline.customiser_setup import install
        from tools.asset_pipeline.validation_report import summary
        installed_root=install(args.source,args.base,args.game_exe,report,refresh=installed_before)
        warnings=summary(installed_root)
    except Exception as error:
        try:
            args.base.mkdir(parents=True,exist_ok=True)
            (args.base/'setup-error.log').write_text(traceback.format_exc(),encoding='utf-8')
        except OSError:pass
        traceback.print_exc()
        sys.stderr.flush()
        if any(str(error).startswith(text) for text in WRONG_COPY_ERRORS):
            print('wrong-input game '+str(error).rstrip('.')+'. '+WRONG_COPY,flush=True)
            return 1
        print('Setup could not finish: '+str(error),flush=True)
        print('Details: '+str(args.base/'setup-error.log'),flush=True)
        return 2
    report.finish(f'Ready with {len(warnings)} warnings. Details: {installed_root/"setup-report.json"}' if warnings else 'Ready')
    return 0


if __name__=='__main__':raise SystemExit(main())
