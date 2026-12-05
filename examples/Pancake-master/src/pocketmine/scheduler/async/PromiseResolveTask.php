<?php

/**
 * 
 * 
 *  ___               _     _____                       
 * |  _ \            ( )_ _(_   _)                      
 * | (_) )  _     _  |  _)_) | |    __    _ _  ___ ___  
 * |    / / _ \ / _ \| | | | | |  / __ \/ _  )  _   _  \
 * | |\ \( (_) ) (_) ) |_| | | | (  ___/ (_| | ( ) ( ) |
 * (_) (_)\___/ \___/ \__)_) (_)  \____)\__ _)_) (_) (_)                                 
 * 
 * This program is private software. No license required.
 * Publication of this program is forbidden and will be punished.
 * 
 * @author RootiTeam
 * @link https://github.com/RootiTeam
 * @author David Minaev
 * @link https://github.com/globalarray
 * 
 * 
 */

declare(strict_types=1);

namespace pocketmine\scheduler\async;

use pocketmine\Server;
use pocketmine\thread\NonThreadSafeValue;
use pocketmine\scheduler\async\exception\AsyncExceptionData;
use pocketmine\scheduler\async\exception\AsyncException;

class PromiseResolveTask extends AsyncTask{

    public const string ASYNC_PROMISE_KEY = "asyncPromiseKey";

    protected \Closure $resolveFn;
    protected NonThreadSafeValue $argv;

    public function __construct(
        AsyncTaskPromise $promise
    ) {
        $this->resolveFn = $promise->getClosure();
        $this->argv = new NonThreadSafeValue($promise->getArgs());

        $this->storeLocal(self::ASYNC_PROMISE_KEY, $promise);
    }
    
    public function onRun() : void{
        try {
            $this->setResult(($this->resolveFn)(...$this->argv->deserialize()));
        } catch (\Throwable $e) {
            $this->setResult($e);
        }
    }

    public function onCompletion(Server $server) : void{
        $promise = $this->fetchLocal(self::ASYNC_PROMISE_KEY);

        if (($result = $this->getResult()) === null) {
            $promise->resolve(null);
            return;
        }

        if ($result instanceof \Throwable) {
            $promise->crash(new AsyncException(new AsyncExceptionData($result)));
            return;
        }

        if ($result instanceof NonThreadSafeValue) {
            $result = $result->deserialize();
        }

        $promise->resolve($result);
    }
}