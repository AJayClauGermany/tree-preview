<?php

namespace Acme\Tools;

use Acme\Base;
use function Acme\helper;

const LIMIT = 3;
define('OTHER', 4);

/**
 * Runs jobs.
 */
#[Attribute]
final class Runner extends Base implements Runnable, Countable
{
    use Loggable;

    public const VERSION = '1';
    private ?string $name = null;
    protected static int $count = 0;

    public function __construct(private int $limit, string $x = 'a')
    {
        parent::__construct();
    }

    // Runs.
    public static function run(array $items, int ...$rest): ?int
    {
        $f = function () {};
        return null;
    }

    abstract protected function stop(): void;
}

interface Runnable
{
    public function start(): void;
}

trait Loggable
{
    public function log(string $m): void {}
}

enum Suit: string
{
    case Hearts = 'H';
    public function label(): string { return ''; }
}

function helper(int $a = 1): int
{
    return $a;
}
