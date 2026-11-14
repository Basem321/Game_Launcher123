using System;
using System.Speech.Recognition;

namespace RadialLauncher
{
    /// <summary>
    /// Push-to-talk voice commands (hold V, say a game or franchise name).
    /// Uses the Windows built-in System.Speech recognizer with a fixed
    /// grammar of every known game / wheel label.
    /// </summary>
    public static class Voice
    {
        static SpeechRecognitionEngine _rec;
        static volatile string _lastPhrase;

        /// <summary>Prepare the recognizer with a grammar of game labels.
        /// Returns false when Windows speech services aren't installed.</summary>
        public static bool Init(string[] phrases)
        {
            if (phrases == null || phrases.Length == 0) return false;
            try
            {
                Dispose();
                SpeechRecognitionEngine rec = new SpeechRecognitionEngine(
                    new System.Globalization.CultureInfo("en-US"));
                Choices choices = new Choices(phrases);
                GrammarBuilder gb = new GrammarBuilder(choices);
                Grammar grammar = new Grammar(gb);
                rec.LoadGrammar(grammar);
                rec.SetInputToDefaultAudioDevice();
                rec.BabbleTimeout = TimeSpan.Zero;
                rec.EndSilenceTimeout = TimeSpan.FromSeconds(0.35);
                rec.SpeechRecognized += delegate(object sender, SpeechRecognizedEventArgs e)
                {
                    if (e.Result != null && e.Result.Confidence > 0.5)
                        _lastPhrase = e.Result.Text;
                };
                _rec = rec;
                return true;
            }
            catch
            {
                _rec = null;
                return false;
            }
        }

        /// <summary>Begin listening while the PTT key is held.</summary>
        public static void StartPTT()
        {
            if (_rec == null) return;
            try
            {
                _lastPhrase = null;
                _rec.RecognizeAsync(RecognizeMode.Multiple);
            }
            catch { }
        }

        /// <summary>Stop listening and return the phrase heard (or null).</summary>
        public static string StopPTT()
        {
            if (_rec == null) return null;
            try
            {
                _rec.RecognizeAsyncStop();
            }
            catch { }

            // Allow brief window for recognition to finish processing buffered audio
            int elapsed = 0;
            while (string.IsNullOrEmpty(_lastPhrase) && elapsed < 150)
            {
                System.Threading.Thread.Sleep(25);
                elapsed += 25;
            }

            string phrase = _lastPhrase;
            _lastPhrase = null;
            return phrase;
        }

        /// <summary>Cleanly unloads grammars and disposes the speech engine.</summary>
        public static void Dispose()
        {
            try
            {
                if (_rec != null)
                {
                    _rec.RecognizeAsyncCancel();
                    _rec.Dispose();
                    _rec = null;
                }
            }
            catch { }
        }
    }
}
