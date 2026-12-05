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

use pocketmine\thread\log\ThreadSafeLogger;
use pocketmine\thread\Worker;

class AsyncWorker extends Worker{

	private ThreadSafeLogger $logger;
	private int $id;

	public function __construct(ThreadSafeLogger $logger, int $id){
		$this->logger = $logger;
		$this->id = $id;
	}

	public function onRun() : void{
		$this->registerClassLoader();
		\GlobalLogger::set($this->logger);

		gc_enable();
		ini_set("memory_limit", '-1');

		global $store;
		$store = [];
	}

	public function handleException(\Throwable $e){
		parent::onUncaughtException($e);
		$this->logger->logException($e);
	}

	public function getLogger() : ThreadSafeLogger{
		return $this->logger;
	}

	public function getThreadName() : string{
		return "Asynchronous Worker #" . $this->id;
	}
}