import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../app/app_scope.dart';
import '../../app/call_result.dart';
import '../../app/config_value.dart';
import '../../bridge/link/config_model.dart' show ConfigValueDto;
import '../../bridge/link/model.dart' as dto;
import '../../design/components/emulator_mark.dart';
import '../../design/components/ls_banner.dart';
import '../../design/icons.dart';
import '../../design/status.dart';
import '../../design/tokens/colors.g.dart';
import '../../design/tokens/size.g.dart';
import '../../design/tokens/space.g.dart';
import '../../design/tokens/type.g.dart';
import '../../l10n/generated/app_localizations.dart';
import '../call_error.dart';
import '../command_line.dart';
import '../home/home_screen.dart' show Clock;
import '../home/status_mapper.dart';

/// The local alias shape, the same as the daemon's (config-and-cli, aliases).
final _aliasShape = RegExp(r'^[a-z0-9][a-z0-9_-]{0,31}$');

/// The reason of a refused config call: the daemon sends code `usage` and the
/// engine's text `<reason>:<echo>` in the message.
String _reason(String message) {
  final i = message.indexOf(':');
  return i < 0 ? message : message.substring(0, i);
}

/// A dialog on wide screens, a bottom sheet on narrow ones (the breakpoint of
/// the art picker). The result is what the content popped, false when closed.
Future<bool> _present(
  BuildContext context,
  Widget Function(BuildContext) body,
) async {
  final wide = MediaQuery.sizeOf(context).width >= LsSize.breakpointMedium;
  bool? result;
  if (wide) {
    result = await showDialog<bool>(
      context: context,
      builder: (ctx) => Dialog(
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: LsSize.breakpointMedium),
          child: body(ctx),
        ),
      ),
    );
  } else {
    result = await showModalBottomSheet<bool>(
      context: context,
      isScrollControlled: true,
      useSafeArea: true,
      constraints: const BoxConstraints(maxWidth: LsSize.breakpointMedium),
      builder: body,
    );
  }
  return result ?? false;
}

/// Shows everything the app knows about one game: names, key, file, where it
/// was found, aliases and each player's last sync.
Future<void> showGameInfo(
  BuildContext context,
  dto.GameEntry game, {
  Clock clock = DateTime.now,
}) async {
  await _present(context, (_) => _GameInfo(game: game, clock: clock));
}

/// Renames the game on this device. True when the name changed.
Future<bool> showRenameGame(BuildContext context, dto.GameEntry game) =>
    _present(context, (_) => _RenameGame(game: game));

/// Lists, adds and removes the game's aliases. True when any changed.
Future<bool> showGameAliases(BuildContext context, dto.GameEntry game) =>
    _present(context, (_) => _GameAliases(game: game));

dto.GameEntry _current(BuildContext context, dto.GameEntry game) {
  for (final g in AppScope.of(context).state.games) {
    if (g.emulator == game.emulator && g.key == game.key) return g;
  }
  return game;
}

bool _hasTerminal(BuildContext context) =>
    AppScope.pickerOf(context)?.needsApply != true;

/// Title, scrolling content and a row of actions: the frame of every dialog.
class _Frame extends StatelessWidget {
  const _Frame({
    required this.title,
    required this.children,
    required this.actions,
  });

  final String title;
  final List<Widget> children;
  final List<Widget> actions;

  @override
  Widget build(BuildContext context) {
    final c = Theme.of(context).extension<LsColors>()!;
    return Padding(
      padding: EdgeInsets.fromLTRB(
        LsSpace.lg,
        LsSpace.lg,
        LsSpace.lg,
        LsSpace.lg + MediaQuery.viewInsetsOf(context).bottom,
      ),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.start,
        spacing: LsSpace.md,
        children: [
          Semantics(
            header: true,
            child: Text(
              title,
              style: LsType.headline.copyWith(color: c.onSurface),
            ),
          ),
          Flexible(
            child: SingleChildScrollView(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                spacing: LsSpace.md,
                children: children,
              ),
            ),
          ),
          Align(
            alignment: Alignment.centerRight,
            child: Wrap(
              spacing: LsSpace.sm,
              runSpacing: LsSpace.xs,
              alignment: WrapAlignment.end,
              children: actions,
            ),
          ),
        ],
      ),
    );
  }
}

class _Cli extends StatelessWidget {
  const _Cli({required this.command});

  final String command;

  @override
  Widget build(BuildContext context) {
    final c = Theme.of(context).extension<LsColors>()!;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      spacing: LsSpace.xs,
      children: [
        Text(
          AppLocalizations.of(context).gameManageCliLabel,
          style: LsType.caption.copyWith(color: c.onSurfaceMuted),
        ),
        CommandLine(command: command),
      ],
    );
  }
}

class _GameInfo extends StatelessWidget {
  const _GameInfo({required this.game, required this.clock});

  final dto.GameEntry game;
  final Clock clock;

  String _source(AppLocalizations l, String? s) => switch (s) {
    'config' => l.gameInfoSourceConfig,
    'emulator' => l.gameInfoSourceEmulator,
    'scan' => l.gameInfoSourceScan,
    _ => l.gameInfoSourceSynced,
  };

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final c = Theme.of(context).extension<LsColors>()!;
    final g = _current(context, game);
    final now = clock();
    final body = LsType.body.copyWith(color: c.onSurface);
    return _Frame(
      title: l.gameInfoTitle,
      actions: [
        TextButton(
          autofocus: true,
          onPressed: () => Navigator.of(context).pop(false),
          child: Text(l.gameInfoClose),
        ),
      ],
      children: [
        _Field(
          label: l.gameInfoName,
          child: Text(gameTitle(g.name, g.key), style: body),
        ),
        _Field(
          label: l.gameInfoEmulator,
          child: Row(
            spacing: LsSpace.sm,
            children: [
              EmulatorMark(emulator: g.emulator, size: LsSize.iconMd),
              Flexible(child: Text(g.emulator, style: body)),
            ],
          ),
        ),
        _Field(
          label: l.gameInfoKey,
          copyKey: const ValueKey('copy-key'),
          copyText: g.key,
          child: Text(g.key, style: LsType.mono.copyWith(color: c.onSurface)),
        ),
        _Field(
          label: l.gameInfoPath,
          copyKey: g.path == null ? null : const ValueKey('copy-path'),
          copyText: g.path,
          child: g.path == null
              ? Text(
                  l.gameInfoNoPath,
                  style: body.copyWith(color: c.onSurfaceMuted),
                )
              : Text(g.path!, style: LsType.mono.copyWith(color: c.onSurface)),
        ),
        _Field(
          label: l.gameInfoSource,
          child: Text(_source(l, g.source), style: body),
        ),
        _Field(
          label: l.gameInfoAliases,
          child: Text(
            g.aliases.isEmpty ? l.gameInfoNone : g.aliases.join(', '),
            style: body,
          ),
        ),
        _Field(
          label: l.gameInfoPlayers,
          child: g.streams.isEmpty
              ? Text(
                  l.gameInfoNoPlayers,
                  style: body.copyWith(color: c.onSurfaceMuted),
                )
              : Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    for (final s in g.streams)
                      Text(
                        l.gameInfoPlayerSynced(
                          s.player,
                          s.lastVersionMs == null
                              ? l.gameInfoNeverSynced
                              : relative(l, now, s.lastVersionMs!.toInt()),
                        ),
                        style: body,
                      ),
                  ],
                ),
        ),
      ],
    );
  }
}

/// A labelled value, with an optional Copy button.
class _Field extends StatelessWidget {
  const _Field({
    required this.label,
    required this.child,
    this.copyKey,
    this.copyText,
  });

  final String label;
  final Widget child;
  final Key? copyKey;
  final String? copyText;

  Future<void> _copy(BuildContext context) async {
    final messenger = ScaffoldMessenger.maybeOf(context);
    final copied = AppLocalizations.of(context).gameInfoCopied;
    await Clipboard.setData(ClipboardData(text: copyText!));
    messenger?.showSnackBar(SnackBar(content: Text(copied)));
  }

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final c = Theme.of(context).extension<LsColors>()!;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(label, style: LsType.caption.copyWith(color: c.onSurfaceMuted)),
        Row(
          crossAxisAlignment: CrossAxisAlignment.center,
          spacing: LsSpace.sm,
          children: [
            Expanded(child: child),
            if (copyKey != null)
              Semantics(
                label: l.gameInfoCopyLabel(label),
                button: true,
                excludeSemantics: true,
                child: TextButton(
                  key: copyKey,
                  style: TextButton.styleFrom(
                    minimumSize: const Size(LsSize.target, LsSize.target),
                  ),
                  onPressed: () => _copy(context),
                  child: Text(l.gameInfoCopy),
                ),
              ),
          ],
        ),
      ],
    );
  }
}

class _RenameGame extends StatefulWidget {
  const _RenameGame({required this.game});

  final dto.GameEntry game;

  @override
  State<_RenameGame> createState() => _RenameGameState();
}

class _RenameGameState extends State<_RenameGame> {
  late final TextEditingController _text = TextEditingController(
    text: gameTitle(widget.game.name, widget.game.key),
  );
  final FocusNode _focus = FocusNode();
  bool _started = false;
  bool _busy = false;
  bool _hasCustom = false;
  String? _error;

  // Config name keys are lowercased (config-and-cli, custom names).
  String get _configKey =>
      'names.${widget.game.emulator}.${widget.game.key.toLowerCase()}';

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_started) return;
    _started = true;
    _loadCustom();
  }

  @override
  void dispose() {
    _text.dispose();
    _focus.dispose();
    super.dispose();
  }

  Future<void> _loadCustom() async {
    final r = await AppScope.of(context).link.configGet(_configKey);
    if (!mounted) return;
    final v = r is CallOk<ConfigValueDto> ? r.value.decoded() : null;
    setState(() => _hasCustom = v != null && v != '');
  }

  String _errorText(AppLocalizations l, dto.ConnectionState s) => switch (s) {
    dto.ConnectionState_Failed(code: 'usage', :final message)
        when _reason(message) == 'config_bad_value' =>
      l.gameRenameErrorInvalid,
    dto.ConnectionState_Failed() => l.gameRenameErrorOther,
    _ => setupErrorText(l, s),
  };

  Future<void> _run(Future<CallResult<void>> Function() call) async {
    final app = AppScope.of(context);
    final l = AppLocalizations.of(context);
    final nav = Navigator.of(context);
    setState(() {
      _busy = true;
      _error = null;
    });
    final r = await call();
    if (!mounted) return;
    switch (r) {
      case CallOk():
        await app.refresh();
        if (!mounted) return;
        nav.pop(true);
      case CallFailed(:final state):
        setState(() {
          _busy = false;
          _error = _errorText(l, state);
        });
        _focus.requestFocus();
    }
  }

  bool get _canSave {
    final t = _text.text.trim();
    return !_busy &&
        t.isNotEmpty &&
        t != gameTitle(widget.game.name, widget.game.key);
  }

  void _save() {
    if (!_canSave) return;
    final link = AppScope.of(context).link;
    _run(() => link.configSet(_configKey, [_text.text.trim()]));
  }

  void _useDetected() {
    final link = AppScope.of(context).link;
    _run(() => link.configUnset(_configKey));
  }

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final c = Theme.of(context).extension<LsColors>()!;
    final g = widget.game;
    return _Frame(
      title: l.gameRenameTitle,
      actions: [
        TextButton(
          onPressed: _busy ? null : () => Navigator.of(context).pop(false),
          child: Text(l.confirmCancel),
        ),
        FilledButton(
          key: const ValueKey('rename-save'),
          onPressed: _canSave ? _save : null,
          child: Text(l.gameRenameSave),
        ),
      ],
      children: [
        if (_error != null) LsBanner(tone: LsStatus.error, message: _error!),
        TextField(
          key: const ValueKey('rename-field'),
          controller: _text,
          focusNode: _focus,
          autofocus: true,
          enabled: !_busy,
          textInputAction: TextInputAction.done,
          maxLength: 200,
          decoration: InputDecoration(
            labelText: l.gameRenameLabel,
            counterText: '',
          ),
          onChanged: (_) => setState(() {}),
          onSubmitted: (_) => _save(),
        ),
        Text(
          l.gameRenameHint,
          style: LsType.caption.copyWith(color: c.onSurfaceMuted),
        ),
        if (_hasCustom)
          Align(
            alignment: Alignment.centerLeft,
            child: OutlinedButton(
              key: const ValueKey('rename-detected'),
              onPressed: _busy ? null : _useDetected,
              child: Text(l.gameRenameUseDetected),
            ),
          ),
        if (_hasTerminal(context))
          _Cli(
            command: 'lemusync games name ${g.key} <name> --emu ${g.emulator}',
          ),
      ],
    );
  }
}

class _GameAliases extends StatefulWidget {
  const _GameAliases({required this.game});

  final dto.GameEntry game;

  @override
  State<_GameAliases> createState() => _GameAliasesState();
}

class _GameAliasesState extends State<_GameAliases> {
  final TextEditingController _text = TextEditingController();
  final FocusNode _focus = FocusNode();
  bool _busy = false;
  bool _changed = false;
  String? _error;

  @override
  void dispose() {
    _text.dispose();
    _focus.dispose();
    super.dispose();
  }

  String _errorText(AppLocalizations l, dto.ConnectionState s) => switch (s) {
    dto.ConnectionState_Failed(code: 'usage', :final message) =>
      switch (_reason(message)) {
        'alias_taken' => l.gameAliasesTaken,
        'alias_invalid' => l.gameAliasesInvalid,
        'alias_is_key' => l.gameAliasesIsKey,
        _ => l.gameAliasesErrorOther,
      },
    dto.ConnectionState_Failed() => l.gameAliasesErrorOther,
    _ => setupErrorText(l, s),
  };

  Future<bool> _run(Future<CallResult<void>> Function() call) async {
    final app = AppScope.of(context);
    final l = AppLocalizations.of(context);
    setState(() {
      _busy = true;
      _error = null;
    });
    final r = await call();
    if (!mounted) return false;
    switch (r) {
      case CallOk():
        await app.refresh();
        if (!mounted) return true;
        setState(() {
          _busy = false;
          _changed = true;
        });
        return true;
      case CallFailed(:final state):
        setState(() {
          _busy = false;
          _error = _errorText(l, state);
        });
        _focus.requestFocus();
        return false;
    }
  }

  Future<void> _add() async {
    final l = AppLocalizations.of(context);
    final alias = _text.text.trim();
    if (_busy || alias.isEmpty) return;
    if (!_aliasShape.hasMatch(alias)) {
      setState(() => _error = l.gameAliasesInvalid);
      return;
    }
    final link = AppScope.of(context).link;
    final g = widget.game;
    final ok = await _run(
      () => link.configSet('aliases.$alias', [
        '${g.emulator}/${g.key.toLowerCase()}',
      ]),
    );
    if (ok && mounted) _text.clear();
  }

  Future<void> _remove(String alias) {
    final link = AppScope.of(context).link;
    return _run(() => link.configUnset('aliases.$alias'));
  }

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final c = Theme.of(context).extension<LsColors>()!;
    final g = _current(context, widget.game);
    return _Frame(
      title: l.gameAliasesTitle,
      actions: [
        TextButton(
          autofocus: true,
          onPressed: () => Navigator.of(context).pop(_changed),
          child: Text(l.gameAliasesDone),
        ),
      ],
      children: [
        if (_error != null) LsBanner(tone: LsStatus.error, message: _error!),
        if (g.aliases.isEmpty)
          Text(
            l.gameAliasesEmpty,
            style: LsType.body.copyWith(color: c.onSurfaceMuted),
          )
        else
          for (final a in g.aliases)
            Row(
              spacing: LsSpace.sm,
              children: [
                Expanded(
                  child: Text(
                    a,
                    style: LsType.mono.copyWith(color: c.onSurface),
                  ),
                ),
                IconButton(
                  key: ValueKey('alias-remove-$a'),
                  tooltip: l.gameAliasesRemove(a),
                  constraints: const BoxConstraints(
                    minWidth: LsSize.target,
                    minHeight: LsSize.target,
                  ),
                  onPressed: _busy ? null : () => _remove(a),
                  icon: const Icon(LsIcons.close),
                ),
              ],
            ),
        Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          spacing: LsSpace.sm,
          children: [
            Expanded(
              child: TextField(
                key: const ValueKey('alias-field'),
                controller: _text,
                focusNode: _focus,
                enabled: !_busy,
                textInputAction: TextInputAction.done,
                decoration: InputDecoration(labelText: l.gameAliasesAddLabel),
                onChanged: (_) => setState(() => _error = null),
                onSubmitted: (_) => _add(),
              ),
            ),
            Padding(
              padding: const EdgeInsets.only(top: LsSpace.xs),
              child: FilledButton(
                key: const ValueKey('alias-add'),
                style: FilledButton.styleFrom(
                  minimumSize: const Size(LsSize.target, LsSize.target),
                ),
                onPressed: _busy || _text.text.trim().isEmpty ? null : _add,
                child: Text(l.gameAliasesAdd),
              ),
            ),
          ],
        ),
        Text(
          l.gameAliasesHint,
          style: LsType.caption.copyWith(
            color:
                _text.text.isNotEmpty &&
                    !_aliasShape.hasMatch(_text.text.trim())
                ? c.attention
                : c.onSurfaceMuted,
          ),
        ),
        if (_hasTerminal(context))
          _Cli(
            command:
                'lemusync games alias ${g.key} <alias> --emu ${g.emulator}',
          ),
      ],
    );
  }
}
