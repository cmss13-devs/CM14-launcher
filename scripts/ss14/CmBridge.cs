using System;
using System.Net.Http.Headers;
using System.Text;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using Splat;
using SS14.Launcher.Api;
using SS14.Launcher.Models;
using SS14.Launcher.Models.ContentManagement;
using SS14.Launcher.Models.Data;
using SS14.Launcher.Models.EngineManager;
using SS14.Launcher.Models.Logins;

namespace SS14.Launcher;

// Compiled into the pinned upstream launcher. One process per join. Only the
// selected account crosses the private stdin pipe, never the SQLite Login table.
internal static class CmBridge
{
    private sealed record Request(string Address, ServerPrivacyPolicyInfo? Accepted);
    private sealed record Login(Guid UserId, string Username, string Token);
    private sealed class Session(LoginInfo login) : LoggedInAccount(login)
    {
        public override AccountLoginStatus Status => AccountLoginStatus.Available;
    }

    internal static LoggedInAccount? Current { get; private set; }
    private static readonly JsonSerializerOptions Json = new(JsonSerializerDefaults.Web);

    private static void Send(object value)
    {
        Console.WriteLine(JsonSerializer.Serialize(value, Json));
        Console.Out.Flush();
    }

    public static async Task<int> Main()
    {
        Console.InputEncoding = Console.OutputEncoding = new UTF8Encoding(false);
        Environment.SetEnvironmentVariable("SS14_LAUNCHER_APPDATA_NAME", "cm14-launcher");
        try
        {
            var request = JsonSerializer.Deserialize<Request>(Console.ReadLine() ?? "", Json);
            if (request == null || !Uri.TryCreate(request.Address, UriKind.Absolute, out var uri)
                || uri.Scheme is not ("ss14" or "ss14s") || uri.UserInfo != "" || uri.Host == "")
                throw new ArgumentException();

            LauncherPaths.CreateDirs();
            var cfg = new DataManager();
            cfg.Load();
            cfg.SetCVar(CVars.DisableSigning, false);
            try
            {
                using var http = HappyEyeballsHttp.CreateHttpClient();
                http.DefaultRequestHeaders.UserAgent.Add(new ProductInfoHeaderValue(
                    LauncherVersion.Name, LauncherVersion.Version?.ToString()));
                http.DefaultRequestHeaders.Add("SS14-Launcher-Fingerprint", cfg.Fingerprint.ToString());
                var services = Locator.CurrentMutable;
                services.RegisterConstant(cfg);
                services.RegisterConstant(http);
                services.RegisterConstant<IEngineManager>(new EngineManagerDynamic());
                services.RegisterConstant(new LoginManager(cfg, new AuthApi(http)));
                services.RegisterConstant(new Updater());
                new ContentManager().Initialize();

                return await Join(request.Address, request.Accepted);
            }
            finally
            {
                Current = null;
                cfg.Close();
            }
        }
        catch (Exception error)
        {
            // Never echo request fields, exceptions containing paths, URLs or tokens.
            Send(new { state = "failed", code = error.GetType().Name });
            return 1;
        }
    }

    private static async Task<int> Join(string address, ServerPrivacyPolicyInfo? accepted)
    {
        var connector = new Connector();
        var finished = new TaskCompletionSource<int>(TaskCreationOptions.RunContinuationsAsynchronously);
        using var timeout = new CancellationTokenSource(TimeSpan.FromMinutes(20));
        var prompted = false;
        connector.PropertyChanged += (_, change) =>
        {
            if (change.PropertyName != nameof(Connector.Status))
                return;
            switch (connector.Status)
            {
                case Connector.ConnectionStatus.AwaitingPrivacyPolicyAcceptance:
                    var policy = connector.PrivacyPolicyInfo!;
                    if (policy == accepted)
                    {
                        connector.ConfirmPrivacyPolicy(PrivacyPolicyAcceptResult.Accepted);
                        break;
                    }
                    prompted = true;
                    Send(new { state = "policy", policy });
                    connector.ConfirmPrivacyPolicy(PrivacyPolicyAcceptResult.Denied);
                    break;
                case Connector.ConnectionStatus.Updating:
                    Send(new { state = "updating" });
                    break;
                case Connector.ConnectionStatus.StartingClient:
                    // Ask only after downloads. CM broker tickets last five minutes.
                    Send(new { state = "starting" });
                    var login = JsonSerializer.Deserialize<Login>(Console.ReadLine() ?? "", Json);
                    if (login == null || login.UserId == Guid.Empty || string.IsNullOrEmpty(login.Token)
                        || string.IsNullOrEmpty(login.Username))
                        throw new InvalidOperationException();
                    Current = new Session(new LoginInfo
                    {
                        UserId = login.UserId,
                        Username = login.Username,
                        Token = new LoginToken(login.Token, DateTimeOffset.MaxValue)
                    });
                    break;
                case Connector.ConnectionStatus.ClientRunning:
                    // Remain alive to drain the stock client's stdout/stderr.
                    timeout.CancelAfter(Timeout.InfiniteTimeSpan);
                    Current = null;
                    Send(new { state = "running" });
                    break;
                case Connector.ConnectionStatus.ClientExited:
                case Connector.ConnectionStatus.ConnectionFailed:
                case Connector.ConnectionStatus.UpdateError:
                case Connector.ConnectionStatus.Cancelled:
                    var success = connector.Status == Connector.ConnectionStatus.ClientExited
                        && !connector.ClientExitedBadly;
                    if (!prompted)
                        Send(new { state = success ? "closed" : "failed",
                            code = connector.FailureCode?.ToString() ?? connector.Status.ToString() });
                    finished.TrySetResult(success || prompted ? 0 : 1);
                    break;
            }
        };
        connector.Connect(address, timeout.Token);
        return await finished.Task;
    }
}
