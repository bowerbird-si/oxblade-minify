<?php

declare(strict_types=1);

namespace OxbladeMinifyConformance;

use Fahlisaputra\Minify\Middleware\MinifyCss;
use Fahlisaputra\Minify\Middleware\MinifyHtml;
use Fahlisaputra\Minify\Middleware\MinifyJavascript;
use Illuminate\Http\Response;
use Illuminate\Support\Facades\Route;
use Illuminate\Support\ServiceProvider;

/** The canned routes of the HTTP cases. Their answer comes from the case in Boot::$plan. */
final class ProbeServiceProvider extends ServiceProvider
{
    public const MIDDLEWARE = [
        'MinifyHtml' => MinifyHtml::class,
        'MinifyCss' => MinifyCss::class,
        'MinifyJavascript' => MinifyJavascript::class,
    ];

    public function boot(): void
    {
        $plan = &Boot::$plan;
        $middleware = array_map(fn (string $name) => self::MIDDLEWARE[$name], $plan['middleware'] ?? []);
        $methods = $plan['methods'] ?? ['GET'];

        $register = function () use ($plan, $middleware, $methods): void {
            Route::match($methods, '/', fn () => $this->answer($plan))->middleware($middleware);
            Route::match($methods, '/probe', fn () => $this->answer($plan))->middleware($middleware);
            Route::match($methods, '/probe/{any?}', fn () => $this->answer($plan))->where('any', '.*')
                ->middleware($middleware);
        };

        if ($plan['web_group'] ?? false) {
            // The README's Laravel 11+ registration: the middleware appended to the `web` group.
            foreach ($middleware as $class) {
                $this->app['router']->pushMiddlewareToGroup('web', $class);
            }

            Route::middleware('web')->group($register);

            return;
        }

        $register();
    }

    /** @return Response|\Illuminate\Http\JsonResponse|\Illuminate\View\View|\Symfony\Component\HttpFoundation\StreamedResponse|\Symfony\Component\HttpFoundation\BinaryFileResponse */
    private function answer(array $plan)
    {
        $html = Json::bytes($plan['html'] ?? '');
        $kind = $plan['kind'] ?? 'page';
        $status = $kind === 'redirect' ? 302 : ($plan['status'] ?? 200);

        $response = match ($kind) {
            'view' => view('page', ['html' => $html] + (array) ($plan['view_data'] ?? [])),
            'json' => response()->json(['html' => $html]),
            'file' => response()->file(self::file($plan), ['Content-Type' => 'text/html']),
            'download' => response()->download(self::file($plan), 'page.html'),
            'stream' => response()->stream(fn () => print $html, $status, ['Content-Type' => 'text/html']),
            'empty' => new Response('', $status),
            'blank' => new Response("\n  \n", $status),
            'redirect' => redirect()->away('https://example.com/next', $status),
            default => new Response($html, $status),
        };

        // the headers the case gives the answer, such as a validator or a content type
        foreach ((array) ($plan['headers'] ?? []) as $name => $value) {
            $response->headers->set($name, $value);
        }

        return $response;
    }

    /** A file with the case's HTML in the application's storage directory, for the file responses. */
    private static function file(array $plan): string
    {
        $path = $plan['base_path'] . '/storage/page.html';
        file_put_contents($path, Json::bytes($plan['html'] ?? ''));

        return $path;
    }
}
