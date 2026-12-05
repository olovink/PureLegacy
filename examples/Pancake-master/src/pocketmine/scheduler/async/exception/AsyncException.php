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

namespace pocketmine\scheduler\async\exception;

use Exception;

class AsyncException extends Exception{

	/** @var AsyncExceptionData */
	protected $asyncData;

	public function __construct(AsyncExceptionData $data){
		parent::__construct($data->getClass() . ": " . $data->getMessage(), $data->getCode());

		$this->asyncData = $data;

		$this->file = $data->getFile();
		$this->line = $data->getLine();
	}

	/**
	 * @return AsyncExceptionData
	 */
	public function getAsyncData() : AsyncExceptionData{
		return $this->asyncData;
	}
}