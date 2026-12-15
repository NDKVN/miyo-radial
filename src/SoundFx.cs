using System;
using System.IO;
using System.Text;

namespace MiyoRadial
{
    public static class SoundFx
    {
        private static readonly byte[] _openWav;
        private static readonly byte[] _hoverWav;
        private static readonly byte[] _selectWav;

        static SoundFx()
        {
            _openWav = BuildSweepWav(480.0, 760.0, 38, 0.16);
            _hoverWav = BuildSweepWav(940.0, 940.0, 14, 0.09);
            _selectWav = BuildTwoToneWav(660.0, 22, 990.0, 38, 0.15);
        }

        public static void PlayOpen(bool enabled)
        {
            Play(enabled, _openWav);
        }

        public static void PlayHover(bool enabled)
        {
            Play(enabled, _hoverWav);
        }

        public static void PlaySelect(bool enabled)
        {
            Play(enabled, _selectWav);
        }

        private static void Play(bool enabled, byte[] wav)
        {
            if (!enabled || wav == null) return;
            try
            {
                NativeMethods.PlaySound(
                    wav,
                    IntPtr.Zero,
                    NativeMethods.SND_MEMORY | NativeMethods.SND_ASYNC | NativeMethods.SND_NODEFAULT);
            }
            catch { }
        }

        private static byte[] BuildSweepWav(double fStart, double fEnd, int durationMs, double amplitude)
        {
            const int sampleRate = 22050;
            int samples = (sampleRate * durationMs) / 1000;
            short[] pcm = new short[samples];
            double phase = 0.0;

            for (int i = 0; i < samples; i++)
            {
                double t = (double)i / samples;
                double freq = fStart + (fEnd - fStart) * t;
                phase += 2.0 * Math.PI * freq / sampleRate;

                // Smooth Hann-like envelope so there are zero clicks/pops
                double env = Math.Sin(Math.PI * t);
                pcm[i] = (short)(Math.Sin(phase) * env * amplitude * 32767.0);
            }
            return WrapPcmWav(pcm, sampleRate);
        }

        private static byte[] BuildTwoToneWav(double f1, int ms1, double f2, int ms2, double amplitude)
        {
            const int sampleRate = 22050;
            int n1 = (sampleRate * ms1) / 1000;
            int n2 = (sampleRate * ms2) / 1000;
            short[] pcm = new short[n1 + n2];

            double phase = 0.0;
            for (int i = 0; i < n1; i++)
            {
                double t = (double)i / n1;
                phase += 2.0 * Math.PI * f1 / sampleRate;
                double env = Math.Sin(Math.PI * t);
                pcm[i] = (short)(Math.Sin(phase) * env * amplitude * 32767.0);
            }

            phase = 0.0;
            for (int i = 0; i < n2; i++)
            {
                double t = (double)i / n2;
                phase += 2.0 * Math.PI * f2 / sampleRate;
                double env = Math.Sin(Math.PI * t);
                pcm[n1 + i] = (short)(Math.Sin(phase) * env * amplitude * 32767.0);
            }
            return WrapPcmWav(pcm, sampleRate);
        }

        private static byte[] WrapPcmWav(short[] pcm, int sampleRate)
        {
            int dataBytes = pcm.Length * 2;
            using (MemoryStream ms = new MemoryStream(44 + dataBytes))
            using (BinaryWriter bw = new BinaryWriter(ms))
            {
                bw.Write(Encoding.ASCII.GetBytes("RIFF"));
                bw.Write(36 + dataBytes);
                bw.Write(Encoding.ASCII.GetBytes("WAVE"));
                bw.Write(Encoding.ASCII.GetBytes("fmt "));
                bw.Write(16);
                bw.Write((short)1); // PCM
                bw.Write((short)1); // Mono
                bw.Write(sampleRate);
                bw.Write(sampleRate * 2);
                bw.Write((short)2);
                bw.Write((short)16);
                bw.Write(Encoding.ASCII.GetBytes("data"));
                bw.Write(dataBytes);
                for (int i = 0; i < pcm.Length; i++)
                {
                    bw.Write(pcm[i]);
                }
                return ms.ToArray();
            }
        }
    }
}
