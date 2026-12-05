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

use Throwable;
use function get_class;
use function is_object;

class AsyncExceptionData{

	/** @var string */
	protected $class;
	/** @var string */
	protected $message;
	/** @var int */
	protected $code;
	/** @var string */
	protected $file;
	/** @var int */
	protected $line;
	/** @var array */
	protected $trace;
	/** @var string */
	protected $traceAsString;
	/** @var AsyncExceptionData|null */
	protected $previous;

	public function __construct(Throwable $original){
		$this->class = get_class($original);
		$this->message = $original->getMessage();
		$this->code = $original->getCode();
		$this->file = $original->getFile();
		$this->line = $original->getLine();
		$this->trace = $original->getTrace();
		$this->traceAsString = $original->getTraceAsString();

		$prev = $original->getPrevious();
		if($prev !== null){
			$this->previous = new AsyncExceptionData($prev);
		}

		foreach($this->trace as &$val){
			if(isset($val["args"])){
				$val["args"] = $this->processArgs($val["args"]);
			}elseif(isset($val["params"])){
				$val["params"] = $this->processArgs($val["params"]);
			}
		}
	}

	private function processArgs(array $args) : array{
		$result = [];

		foreach($args as $arg){
			if(is_object($arg)){
				$result[] = get_class($arg) . " object";
			}elseif(is_array($arg)){
				$result[] = $this->processArgs($arg);
			}else{
				$result[] = $arg;
			}
		}

		return $result;
	}

	/**
	 * @return string
	 */
	public function getClass() : string{
		return $this->class;
	}

	/**
	 * @return string
	 */
	public function getMessage() : string{
		return $this->message;
	}

	/**
	 * @return int
	 */
	public function getCode() : int{
		return $this->code;
	}

	/**
	 * @return string
	 */
	public function getFile() : string{
		return $this->file;
	}

	/**
	 * @return int
	 */
	public function getLine() : int{
		return $this->line;
	}

	/**
	 * @return array
	 */
	public function getTrace() : array{
		return $this->trace;
	}

	/**
	 * @return string
	 */
	public function getTraceAsString() : string{
		return $this->traceAsString;
	}

	/**
	 * @return Throwable|null
	 */
	public function getPrevious() : ?Throwable{
		return $this->previous;
	}

	public function __toString(){
		return $this->message;
	}
}