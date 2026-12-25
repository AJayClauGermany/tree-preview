using System;
using System.Collections.Generic;

namespace Acme.Tools
{
    /// <summary>Runs jobs.</summary>
    [Serializable]
    public abstract class Runner<T> : IRunner, IDisposable where T : class
    {
        private const int Limit = 3;
        private readonly List<T> items = new();
        public event EventHandler Done;

        public Runner(int limit) : base()
        {
            Console.WriteLine(limit);
        }

        public string Name { get; set; } = "x";
        public int Count => items.Count;
        public T this[int index] => items[index];

        // Runs everything.
        public async Task<int> RunAsync(string path, int retries = 3)
        {
            int Local() => 1;
            return Local();
        }

        protected abstract void Stop();
        public static Runner<T> operator +(Runner<T> a, Runner<T> b) => a;
        ~Runner() { }

        private enum State { Idle, Busy = 2 }
    }

    public interface IRunner
    {
        void Start();
    }

    public record Point(int X, int Y);
    public readonly struct Size { public int W; }
    public delegate void Handler(object sender);
}
