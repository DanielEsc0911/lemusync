import 'dart:async';

import 'package:flutter/foundation.dart';

import '../bridge/link/flow_model.dart';
import '../bridge/link/model.dart' as dto;
import '../bridge/link/play.dart';
import 'daemon_link.dart';

/// One play session as the app sees it: the latest step, the question that
/// waits for the user, and how it ended. No UI. It outlives the sheet that
/// shows it: closing the sheet while the emulator runs leaves the session
/// alone (the daemon owns it, architecture §Process model).
///
/// The controller answers a question only when [answer] is called (a user
/// tap) or when the sheet closes on a question ([sheetClosed] sends `Refuse`,
/// as the CLI would on a refused prompt). Each question is answered once.
class PlayController extends ChangeNotifier {
  PlayController(
    this._session, {
    required this.player,
    required this.emulator,
    required this.game,
    this.name,
  });

  final PlaySession _session;
  final String player;
  final String emulator;
  final String game;
  final String? name;

  StreamSubscription<PlayUpdate>? _sub;
  bool _disposed = false;
  PlayStepDto? _step;
  PlayQuestionDto? _question;
  PlayResultDto? _result;
  dto.ConnectionState? _error;
  bool _finished = false;
  bool _started = false;

  /// A sheet shows this session now; its result is on screen already.
  bool sheetOpen = false;

  PlayStepDto? get step => _step;

  /// The question that waits for an answer, or null.
  PlayQuestionDto? get question => _question;
  PlayResultDto? get result => _result;
  dto.ConnectionState? get error => _error;

  /// Done, failed or the stream ended: the session is over.
  bool get finished => _finished;

  /// Whether this session is for the game `emulator/game` (keys compare
  /// without ASCII case, as the daemon does).
  bool isFor(String emulator, String game) =>
      this.emulator.toLowerCase() == emulator.toLowerCase() &&
      this.game.toLowerCase() == game.toLowerCase();

  /// Starts listening; the native session starts with it. Twice does nothing.
  void start() {
    if (_started || _disposed) return;
    _started = true;
    _sub = _session.updates.listen(
      _apply,
      onError: (Object _) =>
          _end(error: const dto.ConnectionState.notRunning()),
      onDone: () => _end(),
    );
  }

  void _apply(PlayUpdate u) {
    if (_finished) return;
    switch (u) {
      case PlayUpdate_Step(:final field0):
        // The same step again changes nothing: no rebuild (a long session
        // may repeat it).
        if (field0 == _step && _question == null) return;
        _step = field0;
        _question = null;
      case PlayUpdate_Question(:final field0):
        _question = field0;
      case PlayUpdate_Done(:final field0):
        _result = field0;
        _question = null;
        _finished = true;
      case PlayUpdate_Failed(:final field0):
        _error = field0;
        _question = null;
        _finished = true;
    }
    if (_finished) _stop();
    _notify();
  }

  void _stop() {
    unawaited(_sub?.cancel());
    _sub = null;
  }

  void _end({dto.ConnectionState? error}) {
    if (_finished) return;
    _error = error ?? _error;
    _question = null;
    _finished = true;
    _stop();
    _notify();
  }

  void _notify() {
    if (!_disposed) notifyListeners();
  }

  /// Sends [a] for the waiting question. False (and nothing sent) when no
  /// question waits, so a double tap answers once.
  bool answer(PlayAnswerDto a) {
    if (_disposed || _question == null) return false;
    _question = null;
    final sent = _session.answer(a);
    _notify();
    return sent;
  }

  /// The sheet closed. On a question that means no: `Refuse`. In any other
  /// state the session keeps running.
  void sheetClosed() {
    if (_question != null) answer(const PlayAnswerDto.refuse());
  }

  @override
  void dispose() {
    _disposed = true;
    unawaited(_sub?.cancel());
    super.dispose();
  }
}
